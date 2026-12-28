//! Agent state: harness cards, model catalog, dock chat timeline, permissions, composer,
//! transcripts and attachments. The Rune-specific views live in `views/agents.rs` and
//! `views/agent_dock.rs`.

use std::collections::VecDeque;
use std::path::PathBuf;

use framekit_core::agent_prefs::load_transcript;
use framekit_core::references::{
    MAX_REFERENCES_PER_PROMPT, copy_to_references, validate_reference_url,
};
use framekit_core::settings::Screen;
use framekit_core::tokens::layout;
use rune::TextEdit;
use serde_json::{Value, json};

use crate::agent::{
    AGENT_AUTH_REQUIRED, AgentBackgroundEvent, AgentClient, AgentEvent, AgentLaunch, AttachmentRef,
    ConfigOption, HarnessCard, HarnessScan, ModelCatalog, OpenSessionResult, PermissionOptionDto,
    PlanEntryDto, agent_config, spawn_agent_worker, value_from_serde,
};
use crate::state::{ActiveDialog, AppState, OnboardingState, ToastKind};

#[derive(Clone, Debug, PartialEq)]
pub enum ChatItem {
    User {
        text: String,
        attachments: Vec<String>,
    },
    Assistant {
        text: String,
    },
    Thought {
        text: String,
        expanded: bool,
    },
    Tool {
        id: String,
        title: String,
        kind: Option<String>,
        status: String,
        raw_input: String,
        raw_output: String,
        expanded: bool,
    },
    Plan {
        entries: Vec<PlanEntryDto>,
    },
    Notice {
        level: String,
        text: String,
    },
    Error {
        message: String,
        stderr_tail: String,
    },
    Usage {
        used: u64,
        size: u64,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingAttachment {
    pub kind: String,
    pub relative_path: Option<String>,
    pub url: Option<String>,
    pub name: String,
    pub mime_type: Option<String>,
    pub size_bytes: Option<u64>,
}

impl PendingAttachment {
    pub fn short_label(&self) -> String {
        if self.kind == "url" {
            "Link".into()
        } else {
            self.name.clone()
        }
    }

    pub fn to_request(&self) -> AttachmentRef {
        AttachmentRef {
            kind: self.kind.clone(),
            path: self.relative_path.clone(),
            url: self.url.clone(),
            name: Some(self.name.clone()),
            mime_type: self.mime_type.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PermissionRequestUi {
    pub permission_id: String,
    pub title: String,
    pub kind: Option<String>,
    pub raw_input: String,
    pub options: Vec<PermissionOptionDto>,
}

#[derive(Clone, Debug)]
pub struct PendingPrompt {
    pub text: String,
    pub attachments: Vec<AttachmentRef>,
    pub selection: Option<framekit_core::agent_context::ContextSelection>,
}

fn canonical_mode_value(value: &str) -> Option<&'static str> {
    if value.eq_ignore_ascii_case("plan") {
        Some("plan")
    } else if value.eq_ignore_ascii_case("build") {
        Some("build")
    } else {
        None
    }
}

fn mode_choice_value(option: &ConfigOption, canonical: &str) -> Option<String> {
    option
        .options
        .iter()
        .find(|choice| choice.value.eq_ignore_ascii_case(canonical))
        .map(|choice| choice.value.clone())
}

pub struct AgentDock {
    pub project_id: String,
    pub project_dir: PathBuf,
    pub harness: Option<String>,
    pub model: Option<String>,
    /// Desired OpenCode mode for the next session ("plan" | "build"); defaults to plan.
    pub open_code_mode: String,
    pub mode_changing: bool,
    pub mode_previous: Option<String>,
    pub session_id: Option<String>,
    /// True while showing a persisted transcript that has not been resumed live yet.
    pub restored: bool,
    pub items: Vec<ChatItem>,
    pub events: Vec<AgentEvent>,
    pub config_options: Vec<ConfigOption>,
    pub running: bool,
    pub stopping: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub pending_permissions: VecDeque<PermissionRequestUi>,
    pub responding_permission: Option<String>,
    pub composer: TextEdit,
    pub attachments: Vec<PendingAttachment>,
    pub model_picker_open: bool,
    pub model_query: TextEdit,
    pub harness_menu_open: bool,
    pub option_menu_open: Option<String>,
    pub notice: Option<String>,
    pub resize_start: Option<f32>,
}

impl AgentDock {
    pub fn new(project_id: String, project_dir: PathBuf) -> Self {
        Self {
            project_id,
            project_dir,
            harness: None,
            model: None,
            open_code_mode: "plan".into(),
            mode_changing: false,
            mode_previous: None,
            session_id: None,
            restored: false,
            items: Vec::new(),
            events: Vec::new(),
            config_options: Vec::new(),
            running: false,
            stopping: false,
            loading: false,
            error: None,
            pending_permissions: VecDeque::new(),
            responding_permission: None,
            composer: TextEdit::new(""),
            attachments: Vec::new(),
            model_picker_open: false,
            model_query: TextEdit::new(""),
            harness_menu_open: false,
            option_menu_open: None,
            notice: None,
            resize_start: None,
        }
    }

    pub fn set_config_options(&mut self, options: Vec<ConfigOption>) {
        if let Some(model) = options
            .iter()
            .find(|option| option.category.as_deref() == Some("model") || option.id == "model")
            .map(ConfigOption::current_string)
        {
            self.model = Some(model);
        }
        self.config_options = options;
        if self.session_id.is_some() && !self.restored {
            self.sync_open_code_mode_from_option();
        }
    }

    pub fn reset_session(&mut self) {
        self.session_id = None;
        self.restored = false;
        self.items.clear();
        self.events.clear();
        self.running = false;
        self.stopping = false;
        self.loading = false;
        self.error = None;
        self.notice = None;
        self.pending_permissions.clear();
        self.responding_permission = None;
        self.config_options.clear();
        self.open_code_mode = "plan".into();
        self.mode_changing = false;
        self.mode_previous = None;
    }

    pub fn is_opencode(&self) -> bool {
        self.harness.as_deref() == Some("opencode")
    }

    /// The OpenCode select option that offers Plan and Build choices.
    pub fn open_code_mode_option(&self) -> Option<&ConfigOption> {
        if !self.is_opencode() {
            return None;
        }
        self.config_options.iter().find(|option| {
            (option.category.as_deref() == Some("mode") || option.id == "mode")
                && option.option_type == "select"
                && mode_choice_value(option, "plan").is_some()
                && mode_choice_value(option, "build").is_some()
        })
    }

    pub fn has_open_code_mode_selector(&self) -> bool {
        self.open_code_mode_option().is_some()
    }

    pub fn selected_open_code_mode(&self) -> &str {
        if self.open_code_mode == "build" {
            "build"
        } else {
            "plan"
        }
    }

    pub fn open_code_mode_target_value(&self, canonical: &str) -> String {
        self.open_code_mode_option()
            .and_then(|option| mode_choice_value(option, canonical))
            .unwrap_or_else(|| canonical.to_string())
    }

    fn sync_open_code_mode_from_option(&mut self) {
        let canonical = self
            .open_code_mode_option()
            .map(ConfigOption::current_string)
            .and_then(|value| canonical_mode_value(&value).map(str::to_string));
        if let Some(canonical) = canonical {
            self.open_code_mode = canonical;
        }
    }

    pub fn current_permission(&self) -> Option<&PermissionRequestUi> {
        self.pending_permissions.front()
    }

    pub fn model_option(&self) -> Option<&ConfigOption> {
        self.config_options
            .iter()
            .find(|option| option.category.as_deref() == Some("model") || option.id == "model")
    }

    pub fn dependent_options(&self) -> Vec<&ConfigOption> {
        let hide_open_code_mode = self.has_open_code_mode_selector();
        self.config_options
            .iter()
            .filter(|option| {
                let is_model = option.category.as_deref() == Some("model") || option.id == "model";
                let is_mode = option.category.as_deref() == Some("mode") || option.id == "mode";
                !is_model && !(hide_open_code_mode && is_mode)
            })
            .collect()
    }

    /// Folds one normalized agent event into the chat timeline.
    pub fn apply_event(&mut self, event: AgentEvent, replay: bool) {
        self.events.push(event.clone());
        match event.event_type.as_str() {
            "user_prompt" => {
                let attachments = event
                    .attachments
                    .iter()
                    .map(|attachment| {
                        if attachment.kind == "url" {
                            attachment
                                .url
                                .clone()
                                .unwrap_or_else(|| "Link".into())
                                .trim_start_matches("https://")
                                .trim_start_matches("http://")
                                .to_string()
                        } else {
                            attachment
                                .name
                                .clone()
                                .or_else(|| attachment.path.clone())
                                .unwrap_or_else(|| "File".into())
                        }
                    })
                    .collect();
                self.items.push(ChatItem::User {
                    text: event.text_str().trim().to_string(),
                    attachments,
                });
            }
            "message_chunk" => {
                let text = event.text_str();
                if text.is_empty() {
                    return;
                }
                match self.items.last_mut() {
                    Some(ChatItem::Assistant { text: existing }) => existing.push_str(text),
                    _ => self.items.push(ChatItem::Assistant {
                        text: text.to_string(),
                    }),
                }
            }
            "thought_chunk" => {
                let text = event.text_str();
                if text.is_empty() {
                    return;
                }
                match self.items.last_mut() {
                    Some(ChatItem::Thought {
                        text: existing,
                        expanded,
                    }) => {
                        existing.push_str(text);
                        if !replay {
                            *expanded = false;
                        }
                    }
                    _ => self.items.push(ChatItem::Thought {
                        text: text.to_string(),
                        expanded: false,
                    }),
                }
            }
            "tool_call" => {
                let id = event.tool_call_id.clone().unwrap_or_default();
                let title = event.title.clone().unwrap_or_else(|| "Tool call".into());
                let raw_input = format_json(event.raw_input.as_ref());
                self.items.push(ChatItem::Tool {
                    id,
                    title,
                    kind: event.tool_kind.clone(),
                    status: event.status.unwrap_or_else(|| "pending".into()),
                    raw_input,
                    raw_output: format_json(event.raw_output.as_ref()),
                    expanded: false,
                });
            }
            "tool_call_update" => {
                let id = event.tool_call_id.unwrap_or_default();
                if let Some(ChatItem::Tool {
                    title,
                    kind,
                    status,
                    raw_input,
                    raw_output,
                    ..
                }) = self.items.iter_mut().rev().find_map(|item| match item {
                    ChatItem::Tool { id: existing, .. } if *existing == id => Some(item),
                    _ => None,
                }) {
                    if let Some(new_title) = event.title {
                        *title = new_title;
                    }
                    if let Some(new_kind) = event.tool_kind {
                        *kind = Some(new_kind);
                    }
                    if let Some(new_status) = event.status {
                        *status = new_status;
                    }
                    if let Some(value) = &event.raw_input {
                        *raw_input = format_json(Some(value));
                    }
                    if let Some(value) = &event.raw_output {
                        *raw_output = format_json(Some(value));
                    }
                }
            }
            "plan" => {
                if let Some(ChatItem::Plan { entries }) = self
                    .items
                    .iter_mut()
                    .rev()
                    .find(|item| matches!(item, ChatItem::Plan { .. }))
                {
                    *entries = event.entries.clone();
                } else {
                    self.items.push(ChatItem::Plan {
                        entries: event.entries.clone(),
                    });
                }
            }
            "config_options" => {
                self.set_config_options(event.config_options);
            }
            "usage" => {
                let used = event.used.unwrap_or(0);
                let size = event.size.unwrap_or(0);
                if let Some(ChatItem::Usage {
                    used: existing_used,
                    size: existing_size,
                }) = self.items.last_mut()
                {
                    *existing_used = used;
                    *existing_size = size;
                } else {
                    self.items.push(ChatItem::Usage { used, size });
                }
            }
            "notice" => {
                let level = event.level.unwrap_or_else(|| "info".into());
                self.items.push(ChatItem::Notice {
                    level,
                    text: event.text.unwrap_or_default(),
                });
            }
            "mode_update" => {
                if let Some(mode) = event.current_mode_id {
                    for option in &mut self.config_options {
                        if option.category.as_deref() == Some("mode") || option.id == "mode" {
                            option.current_value = Value::String(mode.clone());
                        }
                    }
                    if !replay {
                        self.sync_open_code_mode_from_option();
                    }
                }
            }
            "permission_request" => {
                if replay {
                    return;
                }
                let permission_id = event.permission_id.unwrap_or_default();
                if permission_id.is_empty()
                    || self
                        .pending_permissions
                        .iter()
                        .any(|pending| pending.permission_id == permission_id)
                {
                    return;
                }
                let tool = event.tool_call.unwrap_or_default();
                self.pending_permissions.push_back(PermissionRequestUi {
                    permission_id,
                    title: tool.title,
                    kind: tool.kind,
                    raw_input: format_json(tool.raw_input.as_ref()),
                    options: event.options,
                });
            }
            "permission_resolved" => {
                let permission_id = event.permission_id.unwrap_or_default();
                self.pending_permissions
                    .retain(|pending| pending.permission_id != permission_id);
                if self.responding_permission.as_deref() == Some(permission_id.as_str()) {
                    self.responding_permission = None;
                }
                let option_id = event.option_id.unwrap_or_default();
                let outcome = event.outcome.unwrap_or_default();
                let label = if outcome == "cancelled" {
                    "Permission cancelled"
                } else if option_id.contains("allow") {
                    "Permission allowed"
                } else {
                    "Permission denied"
                };
                self.items.push(ChatItem::Notice {
                    level: "permission".into(),
                    text: label.to_string(),
                });
            }
            "session_error" => {
                let message = event
                    .message
                    .unwrap_or_else(|| "The agent session stopped unexpectedly.".into());
                let stderr_tail = event.stderr_tail.unwrap_or_default();
                self.error = Some(message.clone());
                self.items.push(ChatItem::Error {
                    message,
                    stderr_tail,
                });
                self.running = false;
                self.stopping = false;
            }
            "turn_complete" => {
                let reason = event.stop_reason.unwrap_or_default();
                self.running = false;
                self.stopping = false;
                if reason == "cancelled" {
                    self.items.push(ChatItem::Notice {
                        level: "info".into(),
                        text: "Stopped.".into(),
                    });
                } else if reason == "error" && self.error.is_none() {
                    self.error = Some("The turn ended with an error.".into());
                }
            }
            _ => {}
        }
    }

    pub fn toggle_thought(&mut self, index: usize) {
        if let Some(ChatItem::Thought { expanded, .. }) = self.items.get_mut(index) {
            *expanded = !*expanded;
        }
    }

    pub fn toggle_tool(&mut self, index: usize) {
        if let Some(ChatItem::Tool { expanded, .. }) = self.items.get_mut(index) {
            *expanded = !*expanded;
        }
    }
}

pub fn format_json(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(value) => {
            let pretty = serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string());
            if pretty.chars().count() > 1600 {
                let mut out: String = pretty.chars().take(1600).collect();
                out.push_str("\n…");
                out
            } else {
                pretty
            }
        }
    }
}

pub struct AgentUiState {
    pub client: Option<AgentClient>,
    pub cards: Vec<HarnessCard>,
    pub scanned: bool,
    pub scanning: bool,
    pub agents_error: Option<String>,
    pub pending_requests: u32,
    pub catalog: Option<ModelCatalog>,
    pub catalog_loading: bool,
    pub catalog_harness: Option<String>,
    pub dock: Option<AgentDock>,
    pub pending_prompt: Option<PendingPrompt>,
    pub notice: Option<String>,
    pub reference_url: TextEdit,
    pub reference_error: Option<String>,
    pub scan_attempted: bool,
    pub expanded_diagnostics: Option<String>,
}

impl Default for AgentUiState {
    fn default() -> Self {
        Self {
            client: None,
            cards: Vec::new(),
            scanned: false,
            scanning: false,
            agents_error: None,
            pending_requests: 0,
            catalog: None,
            catalog_loading: false,
            catalog_harness: None,
            dock: None,
            pending_prompt: None,
            notice: None,
            reference_url: TextEdit::new(""),
            reference_error: None,
            scan_attempted: false,
            expanded_diagnostics: None,
        }
    }
}

impl AppState {
    pub fn agent_ready(&self) -> bool {
        self.agent_ui.cards.iter().any(HarnessCard::is_ready)
    }

    pub fn agent_card(&self, id: &str) -> Option<&HarnessCard> {
        self.agent_ui.cards.iter().find(|card| card.id == id)
    }

    fn guidance_path(&self) -> PathBuf {
        let candidate =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources/prompts/system.md");
        std::fs::canonicalize(&candidate).unwrap_or(candidate)
    }

    pub fn agent_resources_dir(&self) -> PathBuf {
        self.app_resources
            .clone()
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources"))
    }

    #[allow(dead_code)]
    pub fn agent_prompt_context(&self) -> Option<framekit_core::agent_context::AgentContext> {
        let selection = self.current_agent_selection();
        self.agent_prompt_context_for(selection.as_ref())
    }

    pub fn agent_prompt_context_for(
        &self,
        selection: Option<&framekit_core::agent_context::ContextSelection>,
    ) -> Option<framekit_core::agent_context::AgentContext> {
        let summary = self.selected.as_ref()?;
        let resources = self.agent_resources_dir();
        let model = self
            .agent_ui
            .dock
            .as_ref()
            .and_then(|dock| dock.model.as_deref());
        framekit_core::agent_context::build_agent_context(
            &summary.dir,
            self.paths.data_dir(),
            Some(&resources),
            selection,
            model,
        )
    }

    pub fn ensure_agent(&mut self) -> Result<AgentClient, String> {
        if let Some(client) = &self.agent_ui.client {
            return Ok(client.clone());
        }
        let launch_paths = crate::runtime_paths::agent_host_launch(self.app_resources.as_deref());
        let node_bin = launch_paths.node_bin;
        let entry = launch_paths.entry;
        let runtime_root = launch_paths.runtime_root;
        let config = agent_config(
            self.paths.data_dir(),
            &self.guidance_path(),
            &self.agent_resources_dir(),
            &self.settings.harness_overrides,
        );
        let launch = AgentLaunch {
            node_bin,
            entry,
            runtime_root,
            config,
            log_path: self.paths.logs_dir().join("agent-host.log"),
        };
        let client = spawn_agent_worker(launch, self.agent_bg_tx.clone())?;
        self.agent_ui.client = Some(client.clone());
        Ok(client)
    }

    fn agent_send_request(&mut self, tag: &str, method: &str, params: Value) -> bool {
        match self.ensure_agent() {
            Ok(client) => {
                if client.send(tag, method, params) {
                    self.agent_ui.pending_requests =
                        self.agent_ui.pending_requests.saturating_add(1);
                    true
                } else {
                    self.agent_ui.agents_error =
                        Some("The agent host is not running. Try again.".into());
                    false
                }
            }
            Err(error) => {
                self.agent_ui.agents_error = Some(error.clone());
                self.push_toast(ToastKind::Error, "Agent host unavailable", Some(error));
                false
            }
        }
    }

    pub fn agent_scan(&mut self) {
        if self.agent_ui.scanning {
            return;
        }
        self.agent_ui.scan_attempted = true;
        self.agent_ui.scanning = true;
        self.agent_ui.agents_error = None;
        let overrides = value_from_serde(&self.settings.harness_overrides);
        if !self.agent_send_request("scan", "harness.scan", json!({ "overrides": overrides })) {
            self.agent_ui.scanning = false;
        }
    }

    pub fn agent_locate(&mut self, harness: &str, path: Option<String>) {
        let tag = format!("locate:{harness}");
        let params = json!({
            "harness": harness,
            "path": path,
        });
        if !self.agent_send_request(&tag, "harness.locate", params) {
            self.push_toast(ToastKind::Error, "Could not use that path", None);
        }
    }

    pub fn agent_sign_in(&mut self, harness: &str) {
        let tag = format!("signin:{harness}");
        self.agent_ui.notice = None;
        self.agent_send_request(&tag, "harness.sign_in", json!({ "harness": harness }));
    }

    pub fn agent_cancel_sign_in(&mut self, harness: &str) {
        let tag = format!("cancel_signin:{harness}");
        self.agent_send_request(
            &tag,
            "harness.cancel_sign_in",
            json!({ "harness": harness }),
        );
    }

    pub fn agent_logout(&mut self, harness: &str) {
        let tag = format!("logout:{harness}");
        self.agent_send_request(&tag, "harness.logout", json!({ "harness": harness }));
    }

    pub fn agent_refresh_models(&mut self, harness: &str) {
        self.agent_request_models(harness, true);
    }

    pub fn agent_request_models(&mut self, harness: &str, force: bool) {
        if self.agent_ui.catalog_loading
            && self.agent_ui.catalog_harness.as_deref() == Some(harness)
        {
            return;
        }
        if force || self.agent_ui.catalog_harness.as_deref() != Some(harness) {
            self.agent_ui.catalog = None;
        }
        self.agent_ui.catalog_loading = true;
        self.agent_ui.catalog_harness = Some(harness.to_string());
        let tag = format!("models:{harness}");
        let method = if force {
            "models.refresh"
        } else {
            "models.list"
        };
        if !self.agent_send_request(&tag, method, json!({ "harness": harness })) {
            self.agent_ui.catalog_loading = false;
        }
    }

    pub fn agent_choose_harness(&mut self, harness: &str) {
        self.settings.agent_harness = Some(harness.to_string());
        self.settings.agent_dock_collapsed = false;
        self.persist_settings();
        if self.agent_ui.dock.is_some() {
            self.agent_select_harness(harness);
            return;
        }
        self.agent_ui.catalog = None;
        self.agent_ui.catalog_harness = None;
        self.agent_ui.catalog_loading = false;
        if self.agent_ui.client.is_some()
            && self.agent_card(harness).is_some_and(HarnessCard::is_ready)
        {
            self.agent_request_models(harness, false);
        }
    }

    pub fn agent_toggle_diagnostics(&mut self, harness: &str) {
        if self.agent_ui.expanded_diagnostics.as_deref() == Some(harness) {
            self.agent_ui.expanded_diagnostics = None;
        } else {
            self.agent_ui.expanded_diagnostics = Some(harness.to_string());
        }
    }

    pub fn agent_card_diagnostics(&self, card: &HarnessCard) -> String {
        let mut lines = vec![
            format!("Framekit agent diagnostics — {}", card.name),
            format!("state: {}", card.state),
            format!(
                "version: {}",
                card.version.as_deref().unwrap_or("not found")
            ),
            format!(
                "minimum tested: {} (tested {})",
                card.minimum_version, card.tested_version
            ),
            format!("path: {}", card.path.as_deref().unwrap_or("—")),
            format!(
                "last error: {}",
                card.last_error.as_deref().unwrap_or("none")
            ),
        ];
        if let Some(error) = &card.catalog_error {
            lines.push(format!("catalog error: {error}"));
        }
        if let Some(next) = &card.next_retry_at {
            lines.push(format!("next retry: {next}"));
        }
        lines.extend(card.diagnostics.clone());
        lines.join("\n")
    }

    pub fn agent_refresh_cards(&mut self) {
        self.agent_scan();
    }

    // -----------------------------------------------------------------------
    // Workspace dock lifecycle
    // -----------------------------------------------------------------------

    pub fn agent_enter_project(&mut self) {
        let Some(summary) = self.selected.clone() else {
            return;
        };
        if self
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.project_id == summary.id())
        {
            return;
        }
        self.agent_leave_project();
        let mut dock = AgentDock::new(summary.id().to_string(), summary.dir.clone());
        if let Some(loaded) = load_transcript(&summary.dir) {
            dock.harness = loaded.prefs.harness.clone();
            dock.model = loaded.prefs.model.clone();
            dock.session_id = loaded.prefs.session_id.clone();
            dock.restored = dock.session_id.is_some();
            for value in loaded.events {
                if let Ok(event) = serde_json::from_value::<AgentEvent>(value) {
                    dock.apply_event(event, true);
                }
            }
            if !loaded.warnings.is_empty() {
                dock.notice = Some(format!(
                    "Restored transcript with {} skipped line(s).",
                    loaded.warnings.len()
                ));
            }
        } else {
            dock.harness = self.settings.agent_harness.clone();
            dock.model = dock
                .harness
                .as_deref()
                .and_then(|id| self.settings.agent_models.get(id).cloned());
        }
        self.agent_ui.dock = Some(dock);
        if self.agent_ui.scanned {
            self.agent_select_preferred_if_needed();
        }
        self.hydrate_dock_from_catalog();
        if self.agent_ui.scanned {
            self.agent_ensure_dock_catalog();
        }
    }

    /// Applies the loaded harness catalog's config options to a dock without a live
    /// session (new, reset or restored), keeping the chosen model and pre-session
    /// OpenCode mode intact.
    fn hydrate_dock_from_catalog(&mut self) {
        let Some(catalog) = self.agent_ui.catalog.as_ref() else {
            return;
        };
        let harness = catalog.harness.clone();
        let options = catalog.config_options.clone();
        let catalog_model = catalog.current_model.clone();
        let stored_model = self.settings.agent_models.get(&harness).cloned();
        let Some(dock) = &mut self.agent_ui.dock else {
            return;
        };
        if dock.harness.as_deref() != Some(harness.as_str()) {
            return;
        }
        if dock.session_id.is_some() && !dock.restored {
            return;
        }
        let desired_model = dock.model.clone().or(stored_model).or(catalog_model);
        dock.set_config_options(options);
        if let Some(model) = desired_model {
            if let Some(option) = dock
                .config_options
                .iter_mut()
                .find(|option| option.category.as_deref() == Some("model") || option.id == "model")
            {
                option.current_value = Value::String(model.clone());
            }
            dock.model = Some(model);
        }
    }

    fn agent_select_preferred_if_needed(&mut self) {
        let Some(dock) = &self.agent_ui.dock else {
            return;
        };
        if dock.harness.is_some() {
            return;
        }
        let preferred = self
            .settings
            .agent_harness
            .as_ref()
            .and_then(|id| self.agent_card(id))
            .filter(|card| card.installed || card.is_ready())
            .or_else(|| self.agent_ui.cards.iter().find(|card| card.is_ready()))
            .or_else(|| self.agent_ui.cards.iter().find(|card| card.installed));
        if let Some(card) = preferred {
            let id = card.id.clone();
            let model = self.settings.agent_models.get(&id).cloned();
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.harness = Some(id);
                if dock.model.is_none() {
                    dock.model = model;
                }
            }
        }
    }

    pub fn agent_ensure_dock_catalog(&mut self) {
        let Some(dock) = &self.agent_ui.dock else {
            return;
        };
        let Some(harness) = dock.harness.clone() else {
            return;
        };
        let Some(card) = self.agent_card(&harness) else {
            return;
        };
        let ready = card.is_ready();
        if !ready {
            if self.agent_ui.catalog_harness.as_deref() == Some(harness.as_str()) {
                self.agent_ui.catalog = None;
                self.agent_ui.catalog_harness = None;
                self.agent_ui.catalog_loading = false;
            }
            return;
        }
        if self.agent_ui.catalog_loading {
            return;
        }
        let catalog_loaded = self.agent_ui.catalog_harness.as_deref() == Some(harness.as_str())
            && self
                .agent_ui
                .catalog
                .as_ref()
                .is_some_and(|catalog| catalog.harness == harness);
        if catalog_loaded {
            self.hydrate_dock_from_catalog();
            return;
        }
        self.agent_request_models(&harness, false);
    }

    pub fn agent_leave_project(&mut self) {
        if self.agent_ui.client.is_some()
            && let Some(dock) = &self.agent_ui.dock
            && let Some(session_id) = &dock.session_id
            && !dock.restored
        {
            let tag = "close";
            self.agent_send_request(tag, "session.close", json!({ "sessionId": session_id }));
        }
        self.agent_ui.dock = None;
        self.agent_ui.pending_prompt = None;
    }

    pub fn agent_toggle_dock(&mut self) {
        self.settings.agent_dock_collapsed = !self.settings.agent_dock_collapsed;
        self.persist_settings();
    }

    pub fn agent_select_harness(&mut self, harness: &str) {
        if self
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.running || dock.loading)
        {
            self.push_toast(
                ToastKind::Info,
                "Agent is busy",
                Some("Wait for the current turn to finish before switching harnesses.".into()),
            );
            return;
        }
        let previous_session = self
            .agent_ui
            .dock
            .as_ref()
            .and_then(|dock| dock.session_id.clone());
        if let Some(session_id) = previous_session
            && self
                .agent_ui
                .dock
                .as_ref()
                .is_some_and(|dock| !dock.restored)
        {
            self.agent_send_request("close", "session.close", json!({ "sessionId": session_id }));
        }
        self.settings.agent_harness = Some(harness.to_string());
        self.settings.agent_dock_collapsed = false;
        self.persist_settings();
        self.agent_ui.catalog = None;
        self.agent_ui.catalog_harness = None;
        self.agent_ui.catalog_loading = false;
        let model = self.settings.agent_models.get(harness).cloned();
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.reset_session();
            dock.harness = Some(harness.to_string());
            dock.model = model;
            dock.harness_menu_open = false;
            dock.option_menu_open = None;
            dock.model_picker_open = false;
        }
        self.agent_ensure_dock_catalog();
    }

    pub fn agent_select_model(&mut self, model: &str) {
        let Some(dock) = &mut self.agent_ui.dock else {
            return;
        };
        let Some(harness) = dock.harness.clone() else {
            return;
        };
        dock.model = Some(model.to_string());
        dock.model_picker_open = false;
        dock.model_query = TextEdit::new("");
        dock.harness_menu_open = false;
        dock.option_menu_open = None;
        for option in &mut dock.config_options {
            if option.category.as_deref() == Some("model") || option.id == "model" {
                option.current_value = Value::String(model.to_string());
            }
        }
        self.settings.agent_harness = Some(harness.clone());
        self.settings
            .agent_models
            .insert(harness, model.to_string());
        self.persist_settings();
        let session_id = self
            .agent_ui
            .dock
            .as_ref()
            .and_then(|dock| dock.session_id.clone());
        let live = self
            .agent_ui
            .dock
            .as_ref()
            .is_some_and(|dock| dock.session_id.is_some() && !dock.restored);
        if let (Some(session_id), true) = (session_id, live) {
            if self.agent_ui.dock.as_ref().is_some_and(|dock| dock.running) {
                self.push_toast(
                    ToastKind::Info,
                    "Model change queued for the next turn",
                    Some("Wait for the current turn to finish.".into()),
                );
                return;
            }
            let tag = "model";
            let params = json!({ "sessionId": session_id, "model": model });
            if !self.agent_send_request(tag, "session.set_model", params) {
                self.push_toast(ToastKind::Error, "Could not switch model", None);
            }
        }
    }

    pub fn agent_set_config_option(&mut self, config_id: &str, value: Value) {
        let Some(dock) = &self.agent_ui.dock else {
            return;
        };
        let Some(session_id) = dock.session_id.clone() else {
            self.push_toast(
                ToastKind::Info,
                "Start a chat first",
                Some("Send a message to start the session, then adjust options.".into()),
            );
            return;
        };
        if dock.restored {
            self.push_toast(
                ToastKind::Info,
                "Send a message first",
                Some("Options apply to a live session.".into()),
            );
            return;
        }
        if dock.running {
            self.push_toast(
                ToastKind::Info,
                "Agent is busy",
                Some("Wait for the current turn to finish.".into()),
            );
            return;
        }
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.option_menu_open = None;
        }
        let tag = "config_option";
        let params = json!({
            "sessionId": session_id,
            "configId": config_id,
            "value": value,
        });
        self.agent_send_request(tag, "session.set_config_option", params);
    }

    pub fn agent_set_open_code_mode(&mut self, mode: &str) {
        let Some(canonical) = canonical_mode_value(mode) else {
            return;
        };
        let Some(dock) = self.agent_ui.dock.as_ref() else {
            return;
        };
        if !dock.has_open_code_mode_selector()
            || dock.running
            || dock.stopping
            || dock.loading
            || dock.mode_changing
            || dock.open_code_mode == canonical
        {
            return;
        }
        let Some(config_id) = dock.open_code_mode_option().map(|option| option.id.clone()) else {
            return;
        };
        let value = dock.open_code_mode_target_value(canonical);
        let session_id = dock.session_id.clone();
        let live = session_id.is_some() && !dock.restored;
        let previous = dock.open_code_mode.clone();
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.open_code_mode = canonical.to_string();
            dock.option_menu_open = None;
            dock.error = None;
        }
        if !live {
            return;
        }
        let session_id = session_id.unwrap_or_default();
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.mode_changing = true;
            dock.mode_previous = Some(previous);
        }
        let params = json!({
            "sessionId": session_id,
            "configId": config_id,
            "value": Value::String(value),
        });
        if !self.agent_send_request("mode", "session.set_config_option", params) {
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.mode_changing = false;
                if let Some(previous) = dock.mode_previous.take() {
                    dock.open_code_mode = previous;
                }
            }
            self.push_toast(ToastKind::Error, "Could not switch agent mode", None);
        }
    }

    pub fn agent_toggle_harness_menu(&mut self) {
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.harness_menu_open = !dock.harness_menu_open;
            dock.option_menu_open = None;
        }
    }

    pub fn agent_close_harness_menu(&mut self) {
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.harness_menu_open = false;
        }
    }

    pub fn agent_toggle_option_menu(&mut self, config_id: &str) {
        if let Some(dock) = &mut self.agent_ui.dock {
            if dock.option_menu_open.as_deref() == Some(config_id) {
                dock.option_menu_open = None;
            } else {
                dock.option_menu_open = Some(config_id.to_string());
            }
            dock.harness_menu_open = false;
        }
    }

    pub fn agent_close_option_menu(&mut self) {
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.option_menu_open = None;
        }
    }

    pub fn agent_toggle_model_picker(&mut self) {
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.model_picker_open = !dock.model_picker_open;
            dock.model_query = TextEdit::new("");
        }
    }

    pub fn agent_close_model_picker(&mut self) {
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.model_picker_open = false;
            dock.model_query = TextEdit::new("");
        }
    }

    pub fn agent_new_session(&mut self) {
        let Some(dock) = &mut self.agent_ui.dock else {
            return;
        };
        let session_id = dock.session_id.clone();
        let live = !dock.restored && session_id.is_some();
        dock.reset_session();
        self.agent_ui.pending_prompt = None;
        if live && let Some(session_id) = session_id {
            self.agent_send_request("close", "session.close", json!({ "sessionId": session_id }));
        }
        if self.agent_ui.client.is_some() {
            self.agent_ensure_dock_catalog();
        }
        self.hydrate_dock_from_catalog();
    }

    pub fn agent_restart_after_crash(&mut self) {
        self.agent_new_session();
    }

    pub fn agent_send_prompt(&mut self) {
        let Some(dock_ref) = self.agent_ui.dock.as_ref() else {
            return;
        };
        if dock_ref.loading || dock_ref.running || dock_ref.stopping || dock_ref.mode_changing {
            return;
        }
        let text = dock_ref.composer.text.trim().to_string();
        if text.is_empty() && dock_ref.attachments.is_empty() {
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.error = Some("Write a message or attach a reference first.".into());
            }
            return;
        }
        let Some(harness) = dock_ref.harness.clone() else {
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.error = Some("Connect an agent harness first.".into());
            }
            return;
        };
        let Some(card) = self.agent_card(&harness).cloned() else {
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.error = Some("Connect an agent harness first.".into());
            }
            return;
        };
        if !card.is_ready() {
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.error = Some(match card.state.as_str() {
                    "signed_out" => format!("{} needs you to sign in first.", card.name),
                    "outdated" => format!("Update {} before chatting.", card.name),
                    "missing" => format!("Install {} to start chatting.", card.name),
                    _ => card.status_message.clone(),
                });
            }
            return;
        }
        let attachments: Vec<AttachmentRef> = dock_ref
            .attachments
            .iter()
            .map(PendingAttachment::to_request)
            .collect();
        let live = dock_ref.session_id.is_some() && !dock_ref.restored;
        let resume = dock_ref.session_id.clone();
        let model = dock_ref.model.clone();
        let open_code_mode = if harness == "opencode" {
            let config_id = dock_ref
                .open_code_mode_option()
                .map(|option| option.id.clone())
                .unwrap_or_else(|| "mode".into());
            let value = dock_ref.open_code_mode_target_value(dock_ref.selected_open_code_mode());
            Some((config_id, value))
        } else {
            None
        };
        let cwd = dock_ref.project_dir.display().to_string();
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.composer = TextEdit::new("");
            dock.attachments.clear();
            dock.error = None;
            dock.notice = None;
        }
        let selection = self.current_agent_selection();
        let pending = PendingPrompt {
            text: text.clone(),
            attachments,
            selection,
        };
        self.agent_ui.pending_prompt = Some(pending.clone());
        if live {
            let session_id = resume.unwrap_or_default();
            self.agent_start_prompt(&session_id);
        } else {
            let model_option_id = self
                .agent_ui
                .dock
                .as_ref()
                .and_then(|dock| dock.model_option())
                .map(|option| option.id.clone())
                .unwrap_or_else(|| "model".into());
            if let Some(dock) = &mut self.agent_ui.dock {
                dock.loading = true;
            }
            let mut config = serde_json::Map::new();
            if let Some(model) = model {
                config.insert(model_option_id, Value::String(model));
            }
            if let Some((config_id, value)) = open_code_mode {
                config.insert(config_id, Value::String(value));
            }
            let params = json!({
                "harness": harness,
                "cwd": cwd,
                "configOptions": Value::Object(config),
                "resumeSessionId": resume,
            });
            if !self.agent_send_request("open", "session.open", params) {
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.loading = false;
                    dock.composer = TextEdit::new(text);
                    dock.attachments = pending
                        .attachments
                        .iter()
                        .filter_map(attachment_from_ref)
                        .collect();
                }
                self.agent_ui.pending_prompt = None;
            }
        }
    }

    fn agent_start_prompt(&mut self, session_id: &str) {
        let Some(pending) = self.agent_ui.pending_prompt.take() else {
            return;
        };
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.running = true;
            dock.stopping = false;
            dock.error = None;
        }
        if let Some(ws) = &mut self.workspace {
            ws.changed_files.clear();
        }
        let mut params = json!({
            "sessionId": session_id,
            "text": pending.text,
            "attachments": value_from_serde(&pending.attachments),
        });
        if let Some(context) = self.agent_prompt_context_for(pending.selection.as_ref()) {
            params["context"] = value_from_serde(&context);
        }
        let sent = self.agent_send_request("prompt", "session.prompt", params);
        if sent {
            self.selection_touched_after_prompt();
        } else if let Some(dock) = &mut self.agent_ui.dock {
            dock.running = false;
            dock.error = Some("Could not send the message to the agent.".into());
            if dock.composer.text.trim().is_empty() {
                dock.composer = TextEdit::new(pending.text);
            }
        }
    }

    pub fn agent_cancel_prompt(&mut self) {
        let Some(dock) = &mut self.agent_ui.dock else {
            return;
        };
        if !dock.running || dock.stopping {
            return;
        }
        let Some(session_id) = dock.session_id.clone() else {
            return;
        };
        dock.stopping = true;
        self.agent_send_request(
            "cancel",
            "session.cancel",
            json!({ "sessionId": session_id }),
        );
    }

    pub fn agent_respond_permission(&mut self, permission_id: &str, option_id: Option<String>) {
        if let Some(dock) = &mut self.agent_ui.dock {
            if dock.responding_permission.is_some() {
                return;
            }
            dock.responding_permission = Some(permission_id.to_string());
        }
        let params = match option_id {
            Some(option_id) => json!({
                "permissionId": permission_id,
                "optionId": option_id,
            }),
            None => json!({
                "permissionId": permission_id,
                "cancel": true,
            }),
        };
        let tag = format!("permission:{permission_id}");
        if !self.agent_send_request(&tag, "permission.respond", params)
            && let Some(dock) = &mut self.agent_ui.dock
        {
            dock.responding_permission = None;
        }
    }

    pub fn agent_allow_permission(&mut self, kind: &str) {
        let Some(dock) = &self.agent_ui.dock else {
            return;
        };
        let Some(permission) = dock.current_permission() else {
            return;
        };
        let permission_id = permission.permission_id.clone();
        let option = permission
            .options
            .iter()
            .find(|option| option.kind == kind)
            .map(|option| option.option_id.clone())
            .or_else(|| {
                if kind == "reject_once" {
                    permission
                        .options
                        .iter()
                        .find(|option| option.kind == "reject_always")
                        .map(|option| option.option_id.clone())
                } else if kind == "allow_once" {
                    permission
                        .options
                        .iter()
                        .find(|option| option.kind == "allow_always")
                        .map(|option| option.option_id.clone())
                } else {
                    None
                }
            });
        match option {
            Some(option_id) => self.agent_respond_permission(&permission_id, Some(option_id)),
            None => self.agent_respond_permission(&permission_id, None),
        }
    }

    pub fn agent_dismiss_permission(&mut self) {
        let Some(permission) = self
            .agent_ui
            .dock
            .as_ref()
            .and_then(AgentDock::current_permission)
        else {
            return;
        };
        let permission_id = permission.permission_id.clone();
        self.agent_respond_permission(&permission_id, None);
    }

    pub fn agent_open_file_picker(&mut self, tx: &mut rune::Tx) {
        let options = rune::FileDialogOptions {
            title: "Attach references".into(),
            confirm_label: Some("Attach".into()),
            ..rune::FileDialogOptions::default()
        };
        tx.open_files(options, |state: &mut AppState, result, _tx| match result {
            Ok(Some(paths)) => state.agent_attach_files(paths),
            Ok(None) => {}
            Err(error) => {
                state.agent_set_dock_error(format!("Could not open file picker: {error}"));
            }
        });
    }

    pub fn agent_set_dock_error(&mut self, message: String) {
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.error = Some(message);
        }
    }

    pub fn agent_attach_files(&mut self, paths: Vec<PathBuf>) {
        let Some(project_dir) = self
            .agent_ui
            .dock
            .as_ref()
            .map(|dock| dock.project_dir.clone())
        else {
            return;
        };
        let mut errors = Vec::new();
        for path in paths {
            let already = self
                .agent_ui
                .dock
                .as_ref()
                .map_or(0, |dock| dock.attachments.len());
            if already >= MAX_REFERENCES_PER_PROMPT {
                errors.push(format!(
                    "At most {MAX_REFERENCES_PER_PROMPT} attachments per message."
                ));
                break;
            }
            match copy_to_references(&project_dir, &path) {
                Ok(reference) => {
                    if let Some(dock) = &mut self.agent_ui.dock {
                        dock.attachments.push(PendingAttachment {
                            kind: reference.kind,
                            relative_path: Some(reference.relative_path),
                            url: None,
                            name: reference.name,
                            mime_type: Some(reference.mime_type),
                            size_bytes: Some(reference.size_bytes),
                        });
                    }
                }
                Err(error) => errors.push(error.to_string()),
            }
        }
        if !errors.is_empty() {
            let message = errors.join(" ");
            self.push_toast(
                ToastKind::Error,
                "Could not attach reference",
                Some(message),
            );
        }
    }

    pub fn agent_remove_attachment(&mut self, index: usize) {
        if let Some(dock) = &mut self.agent_ui.dock
            && index < dock.attachments.len()
        {
            dock.attachments.remove(index);
        }
    }

    pub fn agent_open_add_reference(&mut self) {
        self.agent_ui.reference_url = TextEdit::new("");
        self.agent_ui.reference_error = None;
        if let Some(dock) = &mut self.agent_ui.dock {
            dock.model_picker_open = false;
        }
        self.dialog = ActiveDialog::AddReference;
    }

    pub fn agent_submit_add_reference(&mut self) {
        if self.agent_ui.dock.is_none() {
            self.dialog = ActiveDialog::None;
            return;
        }
        let already = self
            .agent_ui
            .dock
            .as_ref()
            .map_or(0, |dock| dock.attachments.len());
        if already >= MAX_REFERENCES_PER_PROMPT {
            self.agent_ui.reference_error = Some(format!(
                "At most {MAX_REFERENCES_PER_PROMPT} attachments per message."
            ));
            return;
        }
        let raw = self.agent_ui.reference_url.text.trim().to_string();
        match validate_reference_url(&raw) {
            Ok(url) => {
                let label = url
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .split('/')
                    .next()
                    .unwrap_or("Link")
                    .to_string();
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.attachments.push(PendingAttachment {
                        kind: "url".into(),
                        relative_path: None,
                        url: Some(url),
                        name: label,
                        mime_type: None,
                        size_bytes: None,
                    });
                }
                self.agent_ui.reference_error = None;
                self.dialog = ActiveDialog::None;
            }
            Err(error) => {
                self.agent_ui.reference_error = Some(error.to_string());
            }
        }
    }

    // -----------------------------------------------------------------------
    // Background events
    // -----------------------------------------------------------------------

    pub fn handle_agent_background_event(&mut self, event: AgentBackgroundEvent) -> bool {
        match event {
            AgentBackgroundEvent::Response { tag, result } => {
                if tag != "__initialize__" {
                    self.agent_ui.pending_requests =
                        self.agent_ui.pending_requests.saturating_sub(1);
                }
                self.handle_agent_response(tag, result);
                true
            }
            AgentBackgroundEvent::Notification { method, params } => {
                self.handle_agent_notification(&method, params);
                true
            }
            AgentBackgroundEvent::Exited { message } => {
                self.agent_ui.client = None;
                self.agent_ui.pending_requests = 0;
                self.agent_ui.scanning = false;
                self.agent_ui.catalog_loading = false;
                if let Some(dock) = &mut self.agent_ui.dock {
                    if dock.running || dock.loading {
                        dock.error = Some(format!("The agent host stopped: {message}"));
                    }
                    dock.running = false;
                    dock.stopping = false;
                    dock.loading = false;
                    dock.responding_permission = None;
                }
                true
            }
            AgentBackgroundEvent::Unavailable { message } => {
                self.agent_ui.agents_error = Some(message.clone());
                self.push_toast(ToastKind::Error, "Agent host unavailable", Some(message));
                true
            }
        }
    }

    fn handle_agent_notification(&mut self, method: &str, params: Value) {
        match method {
            "harness.updated" => {
                if let Some(card_value) = params.get("card")
                    && let Ok(card) = serde_json::from_value::<HarnessCard>(card_value.clone())
                {
                    self.apply_harness_card(card);
                }
            }
            "session.event" => {
                let Some(session_id) = params.get("sessionId").and_then(Value::as_str) else {
                    return;
                };
                let Some(event_value) = params.get("event") else {
                    return;
                };
                if let Ok(event) = serde_json::from_value::<AgentEvent>(event_value.clone()) {
                    let matches = self
                        .agent_ui
                        .dock
                        .as_ref()
                        .and_then(|dock| dock.session_id.as_deref())
                        == Some(session_id);
                    if matches && let Some(dock) = &mut self.agent_ui.dock {
                        dock.apply_event(event, false);
                    }
                }
            }
            _ => {}
        }
    }

    fn apply_harness_card(&mut self, card: HarnessCard) {
        if let Some(existing) = self
            .agent_ui
            .cards
            .iter_mut()
            .find(|existing| existing.id == card.id)
        {
            *existing = card.clone();
        } else {
            self.agent_ui.cards.push(card.clone());
        }
        self.refresh_setup();
        self.agent_select_preferred_if_needed();
        self.agent_ensure_dock_catalog();
    }

    fn handle_agent_response(
        &mut self,
        tag: String,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        if let Some(harness) = tag.strip_prefix("locate:") {
            self.handle_locate_response(harness, result);
            return;
        }
        if let Some(harness) = tag.strip_prefix("signin:") {
            self.handle_signin_response(harness, result);
            return;
        }
        if let Some(harness) = tag.strip_prefix("cancel_signin:") {
            if let Err(error) = result {
                self.push_toast(
                    ToastKind::Error,
                    "Could not cancel sign-in",
                    Some(error.message),
                );
            }
            let _ = harness;
            return;
        }
        if let Some(harness) = tag.strip_prefix("logout:") {
            if let Err(error) = result {
                self.push_toast(ToastKind::Error, "Could not sign out", Some(error.message));
            } else {
                let _ = harness;
                self.agent_ui.notice = Some("Signed out through the harness.".into());
            }
            return;
        }
        if let Some(harness) = tag.strip_prefix("models:") {
            self.handle_models_response(harness, result);
            return;
        }
        if let Some(permission_id) = tag.strip_prefix("permission:") {
            if let Err(error) = result {
                if let Some(dock) = &mut self.agent_ui.dock
                    && dock.responding_permission.as_deref() == Some(permission_id)
                {
                    dock.responding_permission = None;
                }
                self.push_toast(
                    ToastKind::Error,
                    "Permission response failed",
                    Some(error.message),
                );
            }
            return;
        }
        match tag.as_str() {
            "scan" => self.handle_scan_response(result),
            "open" => self.handle_open_response(result),
            "prompt" => self.handle_prompt_response(result),
            "cancel" => {
                if let Err(error) = result {
                    if let Some(dock) = &mut self.agent_ui.dock {
                        dock.stopping = false;
                    }
                    self.push_toast(
                        ToastKind::Error,
                        "Could not stop the agent",
                        Some(error.message),
                    );
                }
            }
            "model" | "config_option" => match result {
                Ok(value) => {
                    if let Ok(options) = serde_json::from_value::<Vec<ConfigOption>>(
                        value.get("configOptions").cloned().unwrap_or(Value::Null),
                    ) && let Some(dock) = &mut self.agent_ui.dock
                    {
                        dock.set_config_options(options);
                    }
                }
                Err(error) => {
                    self.push_toast(
                        ToastKind::Error,
                        "Could not change agent option",
                        Some(error.message),
                    );
                }
            },
            "mode" => {
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.mode_changing = false;
                }
                match result {
                    Ok(value) => {
                        if let Some(dock) = &mut self.agent_ui.dock {
                            dock.mode_previous = None;
                            if let Ok(options) = serde_json::from_value::<Vec<ConfigOption>>(
                                value.get("configOptions").cloned().unwrap_or(Value::Null),
                            ) {
                                dock.set_config_options(options);
                            }
                        }
                    }
                    Err(error) => {
                        if let Some(dock) = &mut self.agent_ui.dock
                            && let Some(previous) = dock.mode_previous.take()
                        {
                            dock.open_code_mode = previous;
                        }
                        self.push_toast(
                            ToastKind::Error,
                            "Could not switch agent mode",
                            Some(error.message),
                        );
                    }
                }
            }
            "close" => {}
            _ => {}
        }
    }

    fn handle_locate_response(
        &mut self,
        harness: &str,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        match result {
            Ok(value) => {
                let path = value
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                match path {
                    Some(path) => {
                        self.settings
                            .harness_overrides
                            .insert(harness.to_string(), path);
                    }
                    None => {
                        self.settings.harness_overrides.remove(harness);
                    }
                }
                self.persist_settings();
                if let Some(card_value) = value.get("card")
                    && let Ok(card) = serde_json::from_value::<HarnessCard>(card_value.clone())
                {
                    self.apply_harness_card(card);
                }
                self.agent_scan();
            }
            Err(error) => {
                let message = error
                    .data
                    .as_ref()
                    .and_then(|data| data.get("message"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| error.message.clone());
                self.agent_ui.agents_error = Some(message.clone());
                self.push_toast(ToastKind::Error, "Could not locate harness", Some(message));
            }
        }
    }

    fn handle_signin_response(
        &mut self,
        harness: &str,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        let _ = harness;
        match result {
            Ok(value) => {
                let started = value
                    .get("started")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mode = value
                    .get("mode")
                    .and_then(Value::as_str)
                    .unwrap_or("terminal");
                let display = value
                    .get("displayCommand")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                if started {
                    self.push_toast(
                        ToastKind::Info,
                        "Terminal opened for sign-in",
                        Some(format!("Finish signing in there: {display}")),
                    );
                } else if mode == "guidance" {
                    self.agent_ui.notice =
                        Some(format!("Sign in from the harness app or run: {display}"));
                    self.push_toast(ToastKind::Info, "Sign in with the harness", Some(display));
                }
            }
            Err(error) => {
                let message = error.message;
                self.push_toast(ToastKind::Error, "Could not start sign-in", Some(message));
            }
        }
    }

    fn handle_models_response(
        &mut self,
        harness: &str,
        result: Result<Value, framekit_core::bridge::RpcError>,
    ) {
        self.agent_ui.catalog_loading = false;
        match result {
            Ok(value) => {
                let Ok(catalog) = serde_json::from_value::<ModelCatalog>(value) else {
                    return;
                };
                self.apply_catalog(catalog);
            }
            Err(error) => {
                if error.code == AGENT_AUTH_REQUIRED {
                    if let Some(card) = self
                        .agent_ui
                        .cards
                        .iter_mut()
                        .find(|card| card.id == harness)
                    {
                        card.state = "signed_out".into();
                        card.status_message = format!(
                            "Sign in with {}",
                            card.sign_in_command
                                .clone()
                                .unwrap_or_else(|| "the harness".into())
                        );
                    }
                    self.agent_ui.catalog = None;
                    self.agent_ui.catalog_harness = None;
                    self.refresh_setup();
                } else {
                    self.agent_ui.agents_error = Some(error.message.clone());
                    if let Some(card) = self
                        .agent_ui
                        .cards
                        .iter_mut()
                        .find(|card| card.id == harness)
                    {
                        card.catalog_error = Some(error.message.clone());
                    }
                    if let Some(dock) = &mut self.agent_ui.dock {
                        dock.error = Some(error.message.clone());
                    }
                }
            }
        }
    }

    fn apply_catalog(&mut self, catalog: ModelCatalog) {
        let harness = catalog.harness.clone();
        if let Some(card) = self
            .agent_ui
            .cards
            .iter_mut()
            .find(|card| card.id == harness)
        {
            card.model_count = catalog.model_count;
            card.current_model = catalog.current_model.clone();
            card.catalog_updated_at = catalog.updated_at.clone();
            card.catalog_revision = catalog.revision;
            card.catalog_error = catalog.error.clone();
            card.next_retry_at = catalog.next_retry_at.clone();
            if catalog.error.is_some() {
                card.state = "error".into();
                card.status_message = catalog
                    .error
                    .clone()
                    .unwrap_or_else(|| "Could not load models".into());
                card.last_error = catalog.error.clone();
            } else if card.installed && card.state != "outdated" {
                card.state = "ready".into();
            }
        }
        self.agent_ui.catalog = Some(catalog);
        self.agent_ui.catalog_harness = Some(harness);
        self.hydrate_dock_from_catalog();
        self.refresh_setup();
    }

    fn handle_scan_response(&mut self, result: Result<Value, framekit_core::bridge::RpcError>) {
        self.agent_ui.scanning = false;
        match result {
            Ok(value) => {
                let Ok(scan) = serde_json::from_value::<HarnessScan>(value) else {
                    self.agent_ui.agents_error =
                        Some("The agent host returned an invalid harness list.".into());
                    return;
                };
                self.agent_ui.cards = scan.harnesses;
                self.agent_ui.scanned = true;
                self.agent_ui.agents_error = None;
                self.refresh_setup();
                self.agent_select_preferred_if_needed();
                self.agent_ensure_dock_catalog();
            }
            Err(error) => {
                self.agent_ui.agents_error = Some(error.message.clone());
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.error = Some(format!("Could not scan harnesses: {}", error.message));
                }
            }
        }
    }

    fn handle_open_response(&mut self, result: Result<Value, framekit_core::bridge::RpcError>) {
        match result {
            Ok(value) => {
                let Ok(opened) = serde_json::from_value::<OpenSessionResult>(value) else {
                    if let Some(dock) = &mut self.agent_ui.dock {
                        dock.loading = false;
                        dock.error = Some("The agent host returned an invalid session.".into());
                    }
                    self.agent_ui.pending_prompt = None;
                    return;
                };
                let pending = self.agent_ui.pending_prompt.take();
                let mut persist = false;
                let mut next_session: Option<String> = None;
                if let Some(dock) = &mut self.agent_ui.dock {
                    let previous_session = dock.session_id.clone();
                    let had_items = !dock.items.is_empty();
                    let was_restored = dock.restored;
                    dock.loading = false;
                    dock.session_id = Some(opened.session_id.clone());
                    dock.restored = false;
                    dock.set_config_options(opened.config_options.clone());
                    if let Some(model) = opened.model.clone() {
                        dock.model = Some(model.clone());
                        self.settings
                            .agent_models
                            .insert(opened.harness.clone(), model);
                        persist = true;
                    }
                    if !opened.resumed && had_items && was_restored {
                        dock.items.clear();
                        dock.events.clear();
                        dock.pending_permissions.clear();
                        dock.items.push(ChatItem::Notice {
                            level: "info".into(),
                            text: "Started a fresh session — this harness does not resume older sessions."
                                .into(),
                        });
                    }
                    let _ = previous_session;
                    next_session = dock.session_id.clone();
                }
                if persist {
                    self.persist_settings();
                }
                self.agent_ui.pending_prompt = pending;
                if let Some(session_id) = next_session {
                    self.agent_start_prompt(&session_id);
                }
            }
            Err(error) => {
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.loading = false;
                    let stderr_tail = error
                        .data
                        .as_ref()
                        .and_then(|data| data.get("stderrTail"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let mut message = error.message.clone();
                    if !stderr_tail.trim().is_empty() {
                        message.push('\n');
                        message.push_str(stderr_tail.trim());
                    }
                    dock.error = Some(message);
                    if let Some(pending) = self.agent_ui.pending_prompt.take() {
                        if dock.composer.text.trim().is_empty() {
                            dock.composer = TextEdit::new(pending.text);
                        }
                        for attachment in &pending.attachments {
                            if let Some(pending_attachment) = attachment_from_ref(attachment) {
                                dock.attachments.push(pending_attachment);
                            }
                        }
                    }
                }
                if error.code == AGENT_AUTH_REQUIRED {
                    self.agent_scan();
                }
            }
        }
    }

    fn handle_prompt_response(&mut self, result: Result<Value, framekit_core::bridge::RpcError>) {
        match result {
            Ok(value) => {
                let stop_reason = value
                    .get("stopReason")
                    .and_then(Value::as_str)
                    .unwrap_or("end_turn");
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.running = false;
                    dock.stopping = false;
                    if stop_reason == "cancelled" && dock.items.last().map(|item| matches!(item, ChatItem::Notice { text, .. } if text == "Stopped.")).unwrap_or(false) {
                        // turn_complete event already added the notice.
                    }
                }
            }
            Err(error) => {
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.running = false;
                    dock.stopping = false;
                    let stderr_tail = error
                        .data
                        .as_ref()
                        .and_then(|data| data.get("stderrTail"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let mut message = error.message.clone();
                    if !stderr_tail.trim().is_empty() {
                        message.push('\n');
                        message.push_str(stderr_tail.trim());
                    }
                    dock.error = Some(message.clone());
                    dock.items.push(ChatItem::Error {
                        message,
                        stderr_tail: stderr_tail.to_string(),
                    });
                }
            }
        }
    }

    pub fn go_to_agents(&mut self) {
        self.navigate(Screen::Agents);
    }
}

fn attachment_from_ref(reference: &AttachmentRef) -> Option<PendingAttachment> {
    if reference.kind == "url" {
        return Some(PendingAttachment {
            kind: "url".into(),
            relative_path: None,
            url: reference.url.clone(),
            name: reference
                .name
                .clone()
                .or_else(|| reference.url.clone())
                .unwrap_or_else(|| "Link".into()),
            mime_type: reference.mime_type.clone(),
            size_bytes: None,
        });
    }
    let path = reference.path.clone()?;
    let name = reference
        .name
        .clone()
        .or_else(|| path.rsplit('/').next().map(str::to_string))
        .unwrap_or_else(|| "File".into());
    Some(PendingAttachment {
        kind: reference.kind.clone(),
        relative_path: Some(path),
        url: None,
        name,
        mime_type: reference.mime_type.clone(),
        size_bytes: None,
    })
}

// ---------------------------------------------------------------------------
// Headless scene fixtures (Phase 3 snapshots and UI tests)
// ---------------------------------------------------------------------------

fn demo_card(id: &str, name: &str, description: &str, state: &str) -> HarnessCard {
    let (version, path, status, last_error) = match id {
        "opencode" => (
            Some("2.6.7".to_string()),
            Some("/opt/homebrew/bin/opencode".to_string()),
            "Connected · 105 models",
            None,
        ),
        "claude" => (
            Some("2.1.308".to_string()),
            Some("/opt/homebrew/bin/claude".to_string()),
            "Sign in with claude auth login",
            None,
        ),
        "antigravity" => (
            Some("1.4.10".to_string()),
            Some("/usr/local/bin/agy".to_string()),
            "Update to 1.5.1+ (found 1.4.10)",
            Some("Version 1.4.10 is older than tested 1.5.1"),
        ),
        _ => (None, None, "Not installed", None),
    };
    let installed = id != "codex";
    let runnable = id == "opencode";
    HarnessCard {
        id: id.to_string(),
        name: name.to_string(),
        description: description.to_string(),
        state: state.to_string(),
        installed,
        path,
        version,
        minimum_version: match id {
            "opencode" => "2.6.7".into(),
            "claude" => "2.1.308".into(),
            "antigravity" => "1.5.1".into(),
            _ => "0.132.0".into(),
        },
        tested_version: match id {
            "opencode" => "2.6.7".into(),
            "claude" => "2.1.308".into(),
            "antigravity" => "1.5.1".into(),
            _ => "0.132.0".into(),
        },
        install_command: match id {
            "claude" => "npm install -g @anthropic-ai/claude-code".into(),
            "antigravity" => "See the Antigravity CLI documentation".into(),
            "codex" => "npm install -g @openai/codex".into(),
            _ => "curl -fsSL https://opencode.ai/install | bash".into(),
        },
        update_command: match id {
            "claude" => "claude update".into(),
            "antigravity" => "Update Antigravity CLI to 1.5.1 or newer".into(),
            "codex" => "npm install -g @openai/codex@latest".into(),
            _ => "opencode upgrade".into(),
        },
        sign_in_command: Some(match id {
            "claude" => "claude auth login".into(),
            "antigravity" => "agy acp --login".into(),
            "codex" => "codex login".into(),
            _ => "opencode auth login".into(),
        }),
        docs_url: "https://opencode.ai/docs/acp/".into(),
        can_sign_in: state == "signed_out" && id != "codex",
        can_locate: true,
        can_logout: runnable,
        status_message: status.to_string(),
        auth_state: Some(match state {
            "ready" => "ready".into(),
            "signed_out" => "signed_out".into(),
            _ => "unknown".into(),
        }),
        account_labels: if runnable {
            vec!["OpenCode account".into()]
        } else {
            vec![]
        },
        model_count: if runnable { 105 } else { 0 },
        current_model: if runnable {
            Some("claude-sonnet-4-5".into())
        } else {
            None
        },
        catalog_updated_at: if runnable {
            Some("2026-12-23T14:30:00Z".into())
        } else {
            None
        },
        catalog_revision: if runnable { 2 } else { 0 },
        catalog_error: None,
        next_retry_at: None,
        searched_paths: vec![
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
            "/Users/ankur/.opencode/bin".into(),
            "/Users/ankur/.bun/bin".into(),
        ],
        diagnostics: vec![
            "searched 8 locations".into(),
            "  /opt/homebrew/bin".into(),
            "  /usr/local/bin".into(),
            "  /Users/ankur/.bun/bin".into(),
        ],
        last_error: last_error.map(str::to_string),
        sign_in_active: false,
    }
}

pub fn demo_cards() -> Vec<HarnessCard> {
    vec![
        demo_card(
            "opencode",
            "OpenCode",
            "Native ACP harness. Uses the OpenCode account already signed in on this device.",
            "ready",
        ),
        demo_card(
            "claude",
            "Claude Code",
            "Claude Code through the bundled official ACP adapter.",
            "signed_out",
        ),
        demo_card(
            "antigravity",
            "Google Antigravity",
            "Native ACP CLI from the installed Antigravity toolchain.",
            "outdated",
        ),
        demo_card(
            "codex",
            "Codex",
            "Codex through the bundled official ACP adapter. Sign in from the Codex app or CLI.",
            "missing",
        ),
    ]
}

fn demo_model_choices(count: usize) -> Vec<crate::agent::ConfigChoice> {
    let named = [
        ("claude-sonnet-4-5", "Claude Sonnet 4.5", "Anthropic"),
        ("claude-opus-4-1", "Claude Opus 4.1", "Anthropic"),
        ("gpt-5-1-codex", "GPT-5.1 Codex", "OpenAI"),
        ("gemini-3-pro", "Gemini 3 Pro", "Google"),
        ("gemini-3-flash", "Gemini 3 Flash", "Google"),
        ("local-qwen-coder", "Qwen3 Coder (local)", "Local"),
    ];
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        if index < named.len() {
            let (value, name, group) = named[index];
            out.push(crate::agent::ConfigChoice {
                value: value.to_string(),
                name: name.to_string(),
                description: None,
                group: Some(group.to_string()),
            });
        } else {
            let generated = count.saturating_sub(named.len()).max(1);
            let offset = index - named.len();
            let block = (offset * 4 / generated).min(3);
            let group = ["Anthropic", "OpenAI", "Google", "Local"][block];
            out.push(crate::agent::ConfigChoice {
                value: format!("model-{:03}", index + 1),
                name: format!("{group} Model {}", index + 1),
                description: None,
                group: Some(group.to_string()),
            });
        }
    }
    out
}

pub fn demo_catalog(harness: &str, count: usize) -> ModelCatalog {
    let choices = demo_model_choices(count);
    ModelCatalog {
        harness: harness.to_string(),
        revision: 2,
        updated_at: Some("2026-12-23T14:30:00Z".into()),
        error: None,
        failure_count: 0,
        next_retry_at: None,
        config_options: vec![
            ConfigOption {
                id: "mode".into(),
                name: "Session Mode".into(),
                description: None,
                category: Some("mode".into()),
                option_type: "select".into(),
                current_value: Value::String("plan".into()),
                options: vec![
                    crate::agent::ConfigChoice {
                        value: "plan".into(),
                        name: "Plan".into(),
                        description: None,
                        group: None,
                    },
                    crate::agent::ConfigChoice {
                        value: "build".into(),
                        name: "Build".into(),
                        description: None,
                        group: None,
                    },
                ],
            },
            ConfigOption {
                id: "model".into(),
                name: "Model".into(),
                description: None,
                category: Some("model".into()),
                option_type: "select".into(),
                current_value: Value::String("claude-sonnet-4-5".into()),
                options: choices,
            },
            ConfigOption {
                id: "thought_level".into(),
                name: "Thinking".into(),
                description: None,
                category: Some("thought_level".into()),
                option_type: "select".into(),
                current_value: Value::String("medium".into()),
                options: vec![
                    crate::agent::ConfigChoice {
                        value: "low".into(),
                        name: "Low".into(),
                        description: None,
                        group: None,
                    },
                    crate::agent::ConfigChoice {
                        value: "medium".into(),
                        name: "Medium".into(),
                        description: None,
                        group: None,
                    },
                    crate::agent::ConfigChoice {
                        value: "high".into(),
                        name: "High".into(),
                        description: None,
                        group: None,
                    },
                ],
            },
            ConfigOption {
                id: "fast_mode".into(),
                name: "Fast mode".into(),
                description: None,
                category: Some("speed".into()),
                option_type: "boolean".into(),
                current_value: Value::Bool(false),
                options: vec![],
            },
        ],
        model_option_id: Some("model".into()),
        current_model: Some("claude-sonnet-4-5".into()),
        model_count: count as u32,
        from_cache: false,
    }
}

fn demo_event(event_type: &str) -> AgentEvent {
    AgentEvent {
        event_type: event_type.to_string(),
        ..AgentEvent::default()
    }
}

fn push_demo_conversation(dock: &mut AgentDock) {
    let mut user = demo_event("user_prompt");
    user.text = Some(
        "Make the opening scene feel like a product launch. Keep the headline bold and add a subtle mint accent."
            .into(),
    );
    dock.apply_event(user, false);
    let mut thought = demo_event("thought_chunk");
    thought.text = Some(
        "The composition uses a paused GSAP timeline on window.__timelines[\"main\"]. Editing the text content is safe; I will keep the clip timings unchanged."
            .into(),
    );
    dock.apply_event(thought, false);
    let mut message = demo_event("message_chunk");
    message.text = Some(
        "I'll update the headline in `index.html` and tighten the timing.\n\n- Bold **launch** headline\n- Mint accent underline\n- 3-second intro hold\n".into(),
    );
    dock.apply_event(message, false);
    let mut tool = demo_event("tool_call");
    tool.tool_call_id = Some("call_1".into());
    tool.title = Some("Edit index.html".into());
    tool.tool_kind = Some("edit".into());
    tool.status = Some("pending".into());
    tool.raw_input =
        Some(json!({"file": "index.html", "change": "Set headline to \"Make the launch loud\""}));
    dock.apply_event(tool, false);
    let mut update = demo_event("tool_call_update");
    update.tool_call_id = Some("call_1".into());
    update.status = Some("completed".into());
    update.raw_output = Some(json!({"ok": true, "changedBytes": 128}));
    dock.apply_event(update, false);
    let mut plan = demo_event("plan");
    plan.entries = vec![
        PlanEntryDto {
            content: "Read project brief and composition".into(),
            priority: "high".into(),
            status: "completed".into(),
        },
        PlanEntryDto {
            content: "Update headline and accent color".into(),
            priority: "high".into(),
            status: "completed".into(),
        },
        PlanEntryDto {
            content: "Validate timings and render a draft preview".into(),
            priority: "medium".into(),
            status: "in_progress".into(),
        },
    ];
    dock.apply_event(plan, false);
    let mut usage = demo_event("usage");
    usage.used = Some(1_840);
    usage.size = Some(128_000);
    dock.apply_event(usage, false);
}

fn push_demo_permission(dock: &mut AgentDock) {
    let mut request = demo_event("permission_request");
    request.permission_id = Some("perm-1".into());
    request.tool_call = Some(crate::agent::PermissionToolCall {
        tool_call_id: "call_2".into(),
        title: "Edit index.html".into(),
        kind: Some("edit".into()),
        status: Some("pending".into()),
        raw_input: Some(json!({
            "file": "index.html",
            "change": "Replace the headline with \"Make the launch loud\"",
            "reason": "Requested by the user"
        })),
    });
    request.options = vec![
        PermissionOptionDto {
            option_id: "allow-once".into(),
            name: "Allow once".into(),
            kind: "allow_once".into(),
        },
        PermissionOptionDto {
            option_id: "allow-always".into(),
            name: "Always allow".into(),
            kind: "allow_always".into(),
        },
        PermissionOptionDto {
            option_id: "reject-once".into(),
            name: "Reject".into(),
            kind: "reject_once".into(),
        },
    ];
    dock.apply_event(request, false);
}

/// Builds a representative dock + harness card set for scenes and headless tests.
pub fn attach_demo_dock(state: &mut AppState, mode: &str) {
    if state.selected.is_none() {
        state.selected = state.demo_projects().into_iter().next();
    }
    let Some(summary) = state.selected.clone() else {
        return;
    };
    state.settings.agent_dock_collapsed = false;
    state.settings.agent_dock_width = layout::AGENT_DOCK_WIDTH;
    let mut cards = demo_cards();
    if mode == "error"
        && let Some(card) = cards.iter_mut().find(|card| card.id == "opencode")
    {
        card.state = "error".into();
        card.status_message = "temporary probe failure".into();
        card.catalog_error = Some("temporary probe failure".into());
        card.last_error = Some("temporary probe failure".into());
        card.next_retry_at = Some("2026-12-23T14:36:00Z".into());
        card.can_logout = false;
    }
    state.agent_ui.cards = cards;
    state.agent_ui.scanned = true;
    state.agent_ui.scanning = false;
    state.agent_ui.scan_attempted = true;
    state.agent_ui.agents_error = None;
    state.agent_ui.pending_requests = 0;
    let model_count = if mode == "model-picker" { 105 } else { 12 };
    let catalog = demo_catalog("opencode", model_count);
    state.agent_ui.catalog = Some(catalog.clone());
    state.agent_ui.catalog_harness = Some("opencode".into());
    state.agent_ui.catalog_loading = false;

    let mut dock = AgentDock::new(
        summary.id().to_string(),
        state.projects_dir.join(summary.meta.folder_name()),
    );
    dock.harness = Some(match mode {
        "signed-out" | "signing-in" => "claude".into(),
        "missing" => "codex".into(),
        "outdated" => "antigravity".into(),
        _ => "opencode".into(),
    });
    dock.model = Some("claude-sonnet-4-5".into());
    if matches!(dock.harness.as_deref(), Some("opencode")) {
        dock.set_config_options(catalog.config_options.clone());
    }
    match mode {
        "empty" => {}
        "chat" | "settings-dock" => {
            push_demo_conversation(&mut dock);
        }
        "streaming" => {
            let mut user = demo_event("user_prompt");
            user.text = Some("Rewrite the opening scene with a bold headline.".into());
            dock.apply_event(user, false);
            let mut thought = demo_event("thought_chunk");
            thought.text = Some("Checking the composition timeline contract.".into());
            dock.apply_event(thought, false);
            let mut message = demo_event("message_chunk");
            message.text = Some("I'll start by updating the headline in `index.html` and then check the composition contract…".into());
            dock.apply_event(message, false);
            let mut tool = demo_event("tool_call");
            tool.tool_call_id = Some("call_1".into());
            tool.title = Some("Read index.html".into());
            tool.tool_kind = Some("read".into());
            tool.status = Some("in_progress".into());
            tool.raw_input = Some(json!({"file": "index.html"}));
            dock.apply_event(tool, false);
            dock.running = true;
        }
        "permission" => {
            push_demo_conversation(&mut dock);
            push_demo_permission(&mut dock);
            dock.running = true;
        }
        "crash" => {
            let mut user = demo_event("user_prompt");
            user.text = Some("Please [crash] now".into());
            dock.apply_event(user, false);
            let mut message = demo_event("message_chunk");
            message.text = Some("About to crash".into());
            dock.apply_event(message, false);
            let mut error = demo_event("session_error");
            error.code = Some("process_exited".into());
            error.message = Some("Agent process exited unexpectedly (code 7)".into());
            error.stderr_tail =
                Some("fake harness crashed token [redacted] email [redacted-email]".into());
            dock.apply_event(error, false);
            let mut turn = demo_event("turn_complete");
            turn.stop_reason = Some("error".into());
            dock.apply_event(turn, false);
            dock.error = Some("Agent process exited unexpectedly (code 7)".into());
        }
        "model-picker" => {
            push_demo_conversation(&mut dock);
            dock.model_picker_open = true;
            dock.model_query = TextEdit::new("");
        }
        "outdated" => {
            dock.model = None;
        }
        "signed-out" | "missing" | "error" | "signing-in" => {
            dock.model = None;
            if mode == "signing-in"
                && let Some(card) = state
                    .agent_ui
                    .cards
                    .iter_mut()
                    .find(|card| card.id == "claude")
            {
                card.sign_in_active = true;
                card.status_message = "Waiting for sign-in in Terminal…".into();
            }
        }
        _ => {}
    }
    state.agent_ui.dock = Some(dock);
    state.refresh_setup();
}

pub fn scene_agents(state: &mut AppState, variant: &str) {
    state.screen = Screen::Agents;
    state.settings.last_screen = Screen::Agents;
    state.dialog = ActiveDialog::None;
    state.onboarding = None;
    state.workspace = None;
    state.agent_ui.cards = demo_cards();
    state.agent_ui.scanned = true;
    state.agent_ui.scanning = false;
    state.agent_ui.scan_attempted = true;
    state.agent_ui.agents_error = None;
    state.agent_ui.notice = None;
    state.agent_ui.expanded_diagnostics = None;
    state.agent_ui.catalog = Some(demo_catalog("opencode", 105));
    state.agent_ui.catalog_harness = Some("opencode".into());
    state.agent_ui.catalog_loading = false;
    match variant {
        "permission" => {
            scene_agents(state, "mix");
            state.agent_ui.cards = Vec::new();
            state.agent_ui.scanning = true;
        }
        "signing-in" => {
            if let Some(card) = state
                .agent_ui
                .cards
                .iter_mut()
                .find(|card| card.id == "claude")
            {
                card.sign_in_active = true;
                card.status_message = "Waiting for sign-in in Terminal…".into();
            }
            if let Some(card) = state
                .agent_ui
                .cards
                .iter_mut()
                .find(|card| card.id == "opencode")
            {
                card.sign_in_active = true;
                card.state = "signed_out".into();
                card.can_sign_in = true;
            }
        }
        "diagnostics" => {
            state.agent_ui.expanded_diagnostics = Some("opencode".into());
        }
        "error" => {
            if let Some(card) = state
                .agent_ui
                .cards
                .iter_mut()
                .find(|card| card.id == "opencode")
            {
                card.state = "error".into();
                card.status_message = "temporary probe failure".into();
                card.catalog_error = Some("temporary probe failure".into());
                card.last_error = Some("temporary probe failure".into());
                card.next_retry_at = Some("2026-12-23T14:36:00Z".into());
                card.can_logout = false;
            }
        }
        "all-ready" => {
            for card in &mut state.agent_ui.cards {
                if card.installed {
                    card.state = "ready".into();
                    card.status_message = "Connected · 105 models".into();
                    card.model_count = 105;
                    card.current_model = Some("claude-sonnet-4-5".into());
                }
            }
        }
        _ => {}
    }
    state.agent_ui.dock = None;
    state.refresh_setup();
}

pub fn scene_onboarding_agent(state: &mut AppState) {
    state.settings.agent_harness = Some("opencode".into());
    state
        .settings
        .agent_models
        .insert("opencode".into(), "claude-sonnet-4-5".into());
    state.agent_ui.cards = demo_cards();
    state.agent_ui.scanned = true;
    state.agent_ui.scanning = false;
    state.agent_ui.scan_attempted = true;
    state.agent_ui.catalog = Some(demo_catalog("opencode", 105));
    state.agent_ui.catalog_harness = Some("opencode".into());
    state.agent_ui.catalog_loading = false;
    state.onboarding = Some(OnboardingState { step: 1 });
    state.refresh_setup();
}

pub fn scene_settings_agents(state: &mut AppState) {
    state.agent_ui.cards = demo_cards();
    state.agent_ui.scanned = true;
    state.agent_ui.scan_attempted = true;
    state.refresh_setup();
}
