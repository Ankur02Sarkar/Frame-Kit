//! Templates screen state: bundled catalogue, covers, preview player, filters and the
//! use-template form + clone action.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use framekit_core::project::Aspect;
use framekit_core::settings::Screen;
use framekit_core::templates::{
    FieldError, Template, TemplateCatalog, TemplateCloneRequest, TemplateFailure, TemplateVariable,
    TemplateVariableType, load_templates, resolve_template_values,
};
use rune::{Image, ImageCache, Player, TextEdit, Waker};
use serde_json::Value;

use crate::state::{ActiveDialog, AppState, ToastKind};

pub const TEMPLATE_SWATCHES: [&str; 6] = [
    "#F2633A", "#5FD4C4", "#3366FF", "#F5C542", "#8B5CF6", "#F6F3EC",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateAspectFilter {
    All,
    Landscape,
    Portrait,
    Square,
}

impl TemplateAspectFilter {
    pub const ALL: [Self; 4] = [Self::All, Self::Landscape, Self::Portrait, Self::Square];

    pub fn id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Landscape => "16-9",
            Self::Portrait => "9-16",
            Self::Square => "1-1",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All aspects",
            Self::Landscape => "16:9",
            Self::Portrait => "9:16",
            Self::Square => "1:1",
        }
    }

    pub fn matches(self, aspect: Aspect) -> bool {
        match self {
            Self::All => true,
            Self::Landscape => aspect == Aspect::Landscape,
            Self::Portrait => aspect == Aspect::Portrait,
            Self::Square => aspect == Aspect::Square,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TemplateDurationFilter {
    Any,
    UpTo10,
    From11To20,
    Over20,
}

impl TemplateDurationFilter {
    pub const ALL: [Self; 4] = [Self::Any, Self::UpTo10, Self::From11To20, Self::Over20];

    pub fn id(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::UpTo10 => "up-to-10",
            Self::From11To20 => "11-20",
            Self::Over20 => "over-20",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Any => "Any length",
            Self::UpTo10 => "≤ 10 s",
            Self::From11To20 => "11–20 s",
            Self::Over20 => "> 20 s",
        }
    }

    pub fn matches(self, duration: f64) -> bool {
        match self {
            Self::Any => true,
            Self::UpTo10 => duration <= 10.0,
            Self::From11To20 => duration > 10.0 && duration <= 20.0,
            Self::Over20 => duration > 20.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TemplateMediaValue {
    pub path: PathBuf,
    pub display_name: String,
    pub bytes: u64,
}

#[derive(Clone, Debug)]
pub struct TemplateFormField {
    pub variable: TemplateVariable,
    pub text: TextEdit,
    pub boolean: bool,
    pub enum_value: String,
    pub media: Option<TemplateMediaValue>,
    pub error: Option<String>,
}

impl TemplateFormField {
    pub fn from_variable(variable: &TemplateVariable) -> Self {
        let default = variable.default_value();
        let text = match &default {
            Value::String(value) => value.clone(),
            Value::Number(number) => number.to_string(),
            Value::Bool(value) => value.to_string(),
            other => other.to_string(),
        };
        let enum_value = if variable.kind == TemplateVariableType::Enum {
            default
                .as_str()
                .map(str::to_string)
                .or_else(|| variable.options.first().map(|option| option.value.clone()))
                .unwrap_or_default()
        } else {
            String::new()
        };
        let boolean = default.as_bool().unwrap_or(false);
        Self {
            variable: variable.clone(),
            text: TextEdit::new(text),
            boolean,
            enum_value,
            media: None,
            error: None,
        }
    }

    pub fn raw_value(&self) -> Value {
        match self.variable.kind {
            TemplateVariableType::Text
            | TemplateVariableType::Longtext
            | TemplateVariableType::Url
            | TemplateVariableType::Color => Value::String(self.text.text.clone()),
            TemplateVariableType::Number => self
                .text
                .text
                .trim()
                .parse::<f64>()
                .map(|number| serde_json::json!(number))
                .unwrap_or_else(|_| Value::String(self.text.text.clone())),
            TemplateVariableType::Boolean => Value::Bool(self.boolean),
            TemplateVariableType::Enum => Value::String(self.enum_value.clone()),
            TemplateVariableType::Media => self.variable.default_value(),
        }
    }

    pub fn media_display(&self) -> String {
        if let Some(media) = &self.media {
            let size = if media.bytes >= 1024 * 1024 {
                format!("{:.1} MB", media.bytes as f64 / (1024.0 * 1024.0))
            } else {
                format!("{:.0} KB", media.bytes as f64 / 1024.0)
            };
            format!("{} · {}", media.display_name, size)
        } else {
            self.variable
                .default
                .as_ref()
                .and_then(Value::as_str)
                .unwrap_or("Template default")
                .to_string()
        }
    }
}

#[derive(Clone, Debug)]
pub struct TemplateForm {
    pub template_id: String,
    pub template_name: String,
    pub project_name: TextEdit,
    pub name_error: Option<String>,
    pub form_error: Option<String>,
    pub fields: Vec<TemplateFormField>,
}

impl TemplateForm {
    pub fn from_template(template: &Template) -> Self {
        Self {
            template_id: template.id().to_string(),
            template_name: template.name().to_string(),
            project_name: TextEdit::new(template.name()),
            name_error: None,
            form_error: None,
            fields: template
                .manifest
                .variables
                .iter()
                .map(TemplateFormField::from_variable)
                .collect(),
        }
    }

    pub fn field(&self, variable_id: &str) -> Option<&TemplateFormField> {
        self.fields
            .iter()
            .find(|field| field.variable.id == variable_id)
    }

    pub fn field_mut(&mut self, variable_id: &str) -> Option<&mut TemplateFormField> {
        self.fields
            .iter_mut()
            .find(|field| field.variable.id == variable_id)
    }
}

pub struct TemplatesUi {
    pub catalog: TemplateCatalog,
    pub selected_id: Option<String>,
    pub search: TextEdit,
    pub aspect_filter: TemplateAspectFilter,
    pub duration_filter: TemplateDurationFilter,
    pub failures: Vec<TemplateFailure>,
    pub covers: HashMap<String, Image>,
    pub cache: Option<ImageCache>,
    pub waker: Option<Waker>,
    pub preview_player: Option<Player>,
    pub preview_template_id: Option<String>,
    pub form: Option<TemplateForm>,
}

impl Default for TemplatesUi {
    fn default() -> Self {
        Self {
            catalog: TemplateCatalog::default(),
            selected_id: None,
            search: TextEdit::new(""),
            aspect_filter: TemplateAspectFilter::All,
            duration_filter: TemplateDurationFilter::Any,
            failures: Vec::new(),
            covers: HashMap::new(),
            cache: None,
            waker: None,
            preview_player: None,
            preview_template_id: None,
            form: None,
        }
    }
}

impl TemplatesUi {
    pub fn from_resources(resources: Option<&Path>) -> Self {
        let mut ui = Self::default();
        ui.reload(resources);
        ui
    }

    pub fn reload(&mut self, resources: Option<&Path>) {
        let catalog = match resources {
            Some(dir) => load_templates(dir),
            None => TemplateCatalog::default(),
        };
        self.failures = catalog.failures.clone();
        self.catalog = catalog;
        let still_valid = self
            .selected_id
            .as_deref()
            .is_some_and(|id| self.catalog.find(id).is_some());
        if !still_valid {
            self.selected_id = self.catalog.templates.first().map(|t| t.id().to_string());
        }
        let valid_ids: Vec<String> = self
            .catalog
            .templates
            .iter()
            .map(|template| template.id().to_string())
            .collect();
        self.covers.retain(|id, _| valid_ids.contains(id));
        self.ensure_covers();
    }

    pub fn set_waker(&mut self, waker: Waker) {
        self.waker = Some(waker);
        self.cache = None;
        self.ensure_covers();
    }

    pub fn ensure_covers(&mut self) {
        if self.cache.is_none() {
            let waker = self
                .waker
                .clone()
                .unwrap_or_else(|| Arc::new(|| {}) as Waker);
            self.cache = Some(ImageCache::new(waker));
        }
        let Some(cache) = &self.cache else {
            return;
        };
        for template in &self.catalog.templates {
            if self.covers.contains_key(template.id()) {
                continue;
            }
            if let Ok(bytes) = fs::read(&template.cover_path) {
                let image = cache.load(bytes);
                let _ = image.wait();
                self.covers.insert(template.id().to_string(), image);
            }
        }
    }

    pub fn selected(&self) -> Option<&Template> {
        self.selected_id
            .as_deref()
            .and_then(|id| self.catalog.find(id))
    }

    pub fn filtered_ids(&self) -> Vec<String> {
        let query = self.search.text.trim().to_lowercase();
        self.catalog
            .templates
            .iter()
            .filter(|template| self.aspect_filter.matches(template.manifest.aspect))
            .filter(|template| self.duration_filter.matches(template.manifest.duration))
            .filter(|template| {
                if query.is_empty() {
                    return true;
                }
                let manifest = &template.manifest;
                let haystack = format!(
                    "{} {} {} {}",
                    manifest.name,
                    manifest.tagline,
                    manifest.description,
                    manifest.tags.join(" ")
                )
                .to_lowercase();
                haystack.contains(&query)
            })
            .map(|template| template.id().to_string())
            .collect()
    }

    pub fn select(&mut self, id: &str) {
        if self.catalog.find(id).is_none() {
            return;
        }
        if self.selected_id.as_deref() == Some(id) {
            return;
        }
        self.selected_id = Some(id.to_string());
        self.sync_preview(true);
    }

    pub fn clear_filters(&mut self) {
        self.search = TextEdit::new("");
        self.aspect_filter = TemplateAspectFilter::All;
        self.duration_filter = TemplateDurationFilter::Any;
    }

    /// Creates/restarts the looping muted preview player for the selected template.
    pub fn sync_preview(&mut self, active: bool) {
        if !active {
            self.stop_preview();
            return;
        }
        let Some(template) = self.selected() else {
            self.stop_preview();
            return;
        };
        let id = template.id().to_string();
        let path = template.preview_path.clone();
        if self.preview_template_id.as_deref() == Some(id.as_str()) && self.preview_player.is_some()
        {
            return;
        }
        self.stop_preview();
        if Path::new(&path).is_file() {
            let player = Player::file(Path::new(&path));
            player.set_looping(true);
            player.set_muted(true);
            player.set_volume(0.0);
            player.play();
            self.preview_player = Some(player);
            self.preview_template_id = Some(id);
        }
    }

    pub fn stop_preview(&mut self) {
        self.preview_player.take();
        self.preview_template_id = None;
    }

    pub fn preview_active(&self) -> bool {
        self.preview_player.is_some()
    }
}

impl AppState {
    pub fn set_templates_waker(&mut self, waker: Waker) {
        self.templates.set_waker(waker);
    }

    pub fn refresh_templates(&mut self) {
        let resources = self.app_resources.clone();
        self.templates.reload(resources.as_deref());
    }

    pub fn open_templates_screen(&mut self) {
        if self.templates.catalog.templates.is_empty() && self.templates.failures.is_empty() {
            self.refresh_templates();
        }
        self.templates
            .sync_preview(self.screen == Screen::Templates);
    }

    pub fn leave_templates_preview(&mut self) {
        self.templates.stop_preview();
    }

    pub fn template_select(&mut self, id: &str) {
        self.templates.select(id);
    }

    pub fn template_set_aspect_filter(&mut self, filter: TemplateAspectFilter) {
        self.templates.aspect_filter = filter;
    }

    pub fn template_set_duration_filter(&mut self, filter: TemplateDurationFilter) {
        self.templates.duration_filter = filter;
    }

    pub fn template_clear_filters(&mut self) {
        self.templates.clear_filters();
    }

    pub fn template_open_use_dialog(&mut self, id: &str) {
        let Some(template) = self.templates.catalog.find(id).cloned() else {
            self.push_toast(
                ToastKind::Error,
                "Template unavailable",
                Some(format!("Template {id} could not be loaded.")),
            );
            return;
        };
        self.templates.form = Some(TemplateForm::from_template(&template));
        self.dialog = ActiveDialog::UseTemplate(id.to_string());
    }

    pub fn template_close_form(&mut self) {
        self.templates.form = None;
        self.dialog = ActiveDialog::None;
    }

    pub fn template_form_clear_error(&mut self, variable_id: &str) {
        if let Some(form) = &mut self.templates.form {
            form.form_error = None;
            if let Some(field) = form.field_mut(variable_id) {
                field.error = None;
            }
        }
    }

    pub fn template_form_set_enum(&mut self, variable_id: &str, value: &str) {
        if let Some(form) = &mut self.templates.form
            && let Some(field) = form.field_mut(variable_id)
        {
            field.enum_value = value.to_string();
            field.error = None;
            form.form_error = None;
        }
    }

    pub fn template_form_toggle_bool(&mut self, variable_id: &str) {
        if let Some(form) = &mut self.templates.form
            && let Some(field) = form.field_mut(variable_id)
        {
            field.boolean = !field.boolean;
            field.error = None;
            form.form_error = None;
        }
    }

    pub fn template_form_set_color(&mut self, variable_id: &str, color: &str) {
        if let Some(form) = &mut self.templates.form
            && let Some(field) = form.field_mut(variable_id)
        {
            field.text = TextEdit::new(color.to_string());
            field.error = None;
            form.form_error = None;
        }
    }

    pub fn template_form_set_media(&mut self, variable_id: &str, path: PathBuf) {
        let Some(form) = &mut self.templates.form else {
            return;
        };
        let Some(field) = form.field_mut(variable_id) else {
            return;
        };
        let bytes = fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
        let display_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("media")
            .to_string();
        field.media = Some(TemplateMediaValue {
            path,
            display_name,
            bytes,
        });
        field.error = None;
        form.form_error = None;
    }

    pub fn template_form_clear_media(&mut self, variable_id: &str) {
        if let Some(form) = &mut self.templates.form
            && let Some(field) = form.field_mut(variable_id)
        {
            field.media = None;
            field.error = None;
            form.form_error = None;
        }
    }

    pub fn template_open_media_picker(&mut self, variable_id: &str, tx: &mut rune::Tx) {
        let Some(field) = self
            .templates
            .form
            .as_ref()
            .and_then(|form| form.field(variable_id))
        else {
            return;
        };
        let variable = field.variable.clone();
        let extensions: Vec<String> = variable.allowed_extensions();
        let kind_label = variable.media_kind().label();
        let title = format!("Choose {} for {}", kind_label, variable.label);
        let options = rune::FileDialogOptions {
            title,
            confirm_label: Some("Use file".into()),
            filters: vec![(kind_label.to_string(), extensions)],
            ..rune::FileDialogOptions::default()
        };
        let var_id = variable_id.to_string();
        tx.open_files(
            options,
            move |state: &mut AppState, result, _tx| match result {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.into_iter().next() {
                        state.template_form_set_media(&var_id, path);
                    }
                }
                Ok(None) => {}
                Err(error) => {
                    if let Some(form) = &mut state.templates.form
                        && let Some(field) = form.field_mut(&var_id)
                    {
                        field.error = Some(format!("Could not open file picker: {error}"));
                    }
                }
            },
        );
    }

    pub fn submit_template_form(&mut self) {
        let Some(form) = self.templates.form.clone() else {
            return;
        };
        let Some(template) = self.templates.catalog.find(&form.template_id).cloned() else {
            self.template_close_form();
            self.push_toast(
                ToastKind::Error,
                "Template unavailable",
                Some("The template could not be loaded.".into()),
            );
            return;
        };
        let name = form.project_name.text.trim().to_string();
        let name_error = if name.is_empty() {
            Some("Give your video a name.".to_string())
        } else if name.chars().count() > 80 {
            Some("Keep the name to 80 characters or fewer.".to_string())
        } else {
            None
        };
        let mut values = BTreeMap::new();
        let mut media = BTreeMap::new();
        for field in &form.fields {
            values.insert(field.variable.id.clone(), field.raw_value());
            if let Some(source) = &field.media {
                media.insert(field.variable.id.clone(), source.path.clone());
            }
        }
        let resolution = resolve_template_values(&template.manifest, &values, &media);
        let field_errors = resolution.as_ref().err().cloned();
        if name_error.is_some() || field_errors.is_some() {
            if let Some(mut current) = self.templates.form.clone() {
                current.name_error = name_error;
                current.form_error = Some("Check the highlighted fields and try again.".into());
                for field in &mut current.fields {
                    field.error = field_errors.as_ref().and_then(|errors| {
                        errors
                            .iter()
                            .find(|error: &&FieldError| error.variable_id == field.variable.id)
                            .map(|error| error.message.clone())
                    });
                }
                self.templates.form = Some(current);
            }
            return;
        }
        let resolved = resolution.expect("validated template values");
        let mut values = resolved.values;
        let media: BTreeMap<String, PathBuf> = resolved
            .media
            .into_iter()
            .filter_map(|item| item.source.map(|source| (item.variable_id, source)))
            .collect();
        // Ensure every manifest variable has a value (resolve always inserts one).
        for variable in &template.manifest.variables {
            values
                .entry(variable.id.clone())
                .or_insert_with(|| variable.default_value());
        }
        let result = self.store.create_from_template(
            &template,
            TemplateCloneRequest {
                name,
                values,
                media,
            },
        );
        match result {
            Ok(created) => {
                let id = created.summary.meta.id.clone();
                let project_name = created.summary.meta.name.clone();
                let prompt = created.prompt.clone();
                self.templates.form = None;
                self.dialog = ActiveDialog::None;
                self.reload_projects();
                self.selected = self.find_project(&id).cloned().or(Some(created.summary));
                self.screen = Screen::Project;
                self.settings.last_screen = Screen::Project;
                self.settings.last_project_id = Some(id);
                self.settings.agent_dock_collapsed = false;
                self.persist_settings();
                self.enter_workspace();
                if let Some(dock) = &mut self.agent_ui.dock {
                    dock.composer = TextEdit::new(prompt);
                    dock.notice = Some(
                        "Template values applied. Edit the prompt if you like, then send it to start customizing."
                            .into(),
                    );
                }
                self.push_toast(
                    ToastKind::Success,
                    "Video created from template",
                    Some(project_name),
                );
            }
            Err(error) => {
                let message = self.project_error(&error);
                if let Some(mut current) = self.templates.form.clone() {
                    current.form_error = Some(message);
                    self.templates.form = Some(current);
                }
            }
        }
    }

    pub fn template_scene_fixture(&mut self, kind: &str) {
        self.screen = Screen::Templates;
        self.seed_demo_projects();
        self.refresh_templates();
        self.templates.clear_filters();
        self.templates.form = None;
        self.dialog = ActiveDialog::None;
        match kind {
            "detail" => {
                self.templates.select("launch-promo");
            }
            "social" => {
                self.templates.select("social-reel");
            }
            "filter" => {
                self.templates.select("social-reel");
                self.templates.duration_filter = TemplateDurationFilter::From11To20;
                self.templates.aspect_filter = TemplateAspectFilter::Portrait;
            }
            "list-detail" => {
                self.templates.select("list-explainer");
            }
            "form" => {
                self.templates.select("launch-promo");
                self.template_open_use_dialog("launch-promo");
            }
            "form-errors" => {
                self.templates.select("launch-promo");
                self.template_open_use_dialog("launch-promo");
                if let Some(form) = &mut self.templates.form {
                    form.name_error = Some("Give your video a name.".into());
                    form.form_error = Some("Check the highlighted fields and try again.".into());
                    for field in &mut form.fields {
                        match field.variable.id.as_str() {
                            "headline" => {
                                field.error = Some("Headline is required".into());
                            }
                            "brand_color" => {
                                field.error = Some("Brand color must be a #RRGGBB color".into());
                            }
                            "screenshot" => {
                                field.error = Some("Screenshot is 18.4 MB (max 15.0 MB)".into());
                            }
                            _ => {}
                        }
                    }
                }
            }
            "form-media" => {
                self.templates.select("launch-promo");
                self.template_open_use_dialog("launch-promo");
                let sample = self
                    .templates
                    .catalog
                    .find("launch-promo")
                    .map(|template| PathBuf::from(&template.cover_path))
                    .unwrap_or_default();
                self.template_form_set_media("logo", sample);
                self.template_form_set_media("screenshot", {
                    let root = self.templates.catalog.root.clone();
                    root.join("launch-promo/assets/template/screenshot-default.svg")
                });
            }
            "form-large" => {
                self.templates.select("list-explainer");
                self.template_open_use_dialog("list-explainer");
            }
            "empty" => {
                self.templates.search = TextEdit::new("zzzz-no-template");
            }
            "error" => {
                self.templates.catalog.templates.clear();
                self.templates.selected_id = None;
                self.templates.stop_preview();
                self.templates.failures = vec![
                    TemplateFailure {
                        folder: "launch-promo".into(),
                        reason: "template cover is missing: cover.png".into(),
                    },
                    TemplateFailure {
                        folder: "broken-concept".into(),
                        reason: "invalid template.json: expected value at line 1".into(),
                    },
                ];
            }
            _ => {}
        }
        if kind == "error" || kind == "empty" {
            self.templates.stop_preview();
        } else {
            self.templates.sync_preview(true);
        }
    }

    /// Async preview player polling; returns true whenever a frame needs redraw.
    pub fn poll_templates(&mut self) -> bool {
        if self.screen != Screen::Templates {
            return false;
        }
        self.templates.preview_active()
    }
}
