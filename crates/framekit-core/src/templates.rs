//! Bundled video templates: manifest/HTML contract validation, typed variable validation, safe
//! value application, project cloning and the persisted `.framekit/template.json` record.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use url::Url;
use uuid::Uuid;

use crate::error::{CoreError, CoreResult};
use crate::project::{
    Aspect, ProjectMeta, ProjectSummary, ProjectTemplateRef, is_supported_fps,
    normalize_display_name, now_iso, slugify, validate_duration,
};
use crate::scaffold::{GSAP_JS, GSAP_NOTICE};
use crate::settings::write_atomic;
use crate::store::ProjectStore;

pub const TEMPLATE_SCHEMA_VERSION: u32 = 1;
pub const TEMPLATE_RECORD_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_IMAGE_MAX_BYTES: u64 = 15 * 1024 * 1024;
pub const DEFAULT_VIDEO_MAX_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_TEXT_LENGTH: usize = 500;
pub const MAX_LONGTEXT_LENGTH: usize = 2000;
pub const MAX_URL_LENGTH: usize = 500;

const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "svg"];
const VIDEO_EXTENSIONS: &[&str] = &["mp4", "webm", "mov"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TemplateVariableType {
    #[default]
    Text,
    Longtext,
    Color,
    Number,
    Boolean,
    Enum,
    Url,
    Media,
}

impl TemplateVariableType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Longtext => "longtext",
            Self::Color => "color",
            Self::Number => "number",
            Self::Boolean => "boolean",
            Self::Enum => "enum",
            Self::Url => "url",
            Self::Media => "media",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MediaKind {
    #[default]
    Image,
    Video,
}

impl MediaKind {
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Image => IMAGE_EXTENSIONS,
            Self::Video => VIDEO_EXTENSIONS,
        }
    }

    pub fn default_max_bytes(self) -> u64 {
        match self {
            Self::Image => DEFAULT_IMAGE_MAX_BYTES,
            Self::Video => DEFAULT_VIDEO_MAX_BYTES,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateVariable {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: TemplateVariableType,
    pub label: String,
    pub description: String,
    pub required: bool,
    pub default: Option<Value>,
    pub placeholder: Option<String>,
    pub max_length: Option<usize>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub step: Option<f64>,
    pub unit: Option<String>,
    pub options: Vec<TemplateOption>,
    pub media_kind: Option<MediaKind>,
    pub accept: Vec<String>,
    pub max_bytes: Option<u64>,
    pub group: Option<String>,
}

impl Default for TemplateVariable {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: TemplateVariableType::Text,
            label: String::new(),
            description: String::new(),
            required: false,
            default: None,
            placeholder: None,
            max_length: None,
            min: None,
            max: None,
            step: None,
            unit: None,
            options: Vec::new(),
            media_kind: None,
            accept: Vec::new(),
            max_bytes: None,
            group: None,
        }
    }
}

impl TemplateVariable {
    pub fn media_kind(&self) -> MediaKind {
        self.media_kind.unwrap_or_default()
    }

    pub fn allowed_extensions(&self) -> Vec<String> {
        if !self.accept.is_empty() {
            return self
                .accept
                .iter()
                .map(|value| value.trim_start_matches('.').to_ascii_lowercase())
                .filter(|value| !value.is_empty())
                .collect();
        }
        self.media_kind()
            .extensions()
            .iter()
            .map(|value| (*value).to_string())
            .collect()
    }

    pub fn max_media_bytes(&self) -> u64 {
        self.max_bytes
            .unwrap_or_else(|| self.media_kind().default_max_bytes())
    }

    pub fn default_value(&self) -> Value {
        self.default.clone().unwrap_or(Value::Null)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateCapability {
    pub id: String,
    pub required: bool,
    pub description: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TemplateManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub tagline: String,
    pub description: String,
    pub version: String,
    pub aspect: Aspect,
    pub fps: u32,
    pub duration: f64,
    pub tags: Vec<String>,
    pub cover: String,
    pub preview: String,
    pub prompt: String,
    pub required_skills: Vec<String>,
    pub capabilities: Vec<TemplateCapability>,
    pub license: String,
    pub source: String,
    pub variables: Vec<TemplateVariable>,
}

impl Default for TemplateManifest {
    fn default() -> Self {
        Self {
            schema_version: TEMPLATE_SCHEMA_VERSION,
            id: String::new(),
            name: String::new(),
            tagline: String::new(),
            description: String::new(),
            version: String::new(),
            aspect: Aspect::Landscape,
            fps: 30,
            duration: 10.0,
            tags: Vec::new(),
            cover: "cover.png".into(),
            preview: "preview.mp4".into(),
            prompt: String::new(),
            required_skills: Vec::new(),
            capabilities: Vec::new(),
            license: "Original work (Framekit)".into(),
            source: "bundled:framekit".into(),
            variables: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Template {
    pub manifest: TemplateManifest,
    pub folder: String,
    pub cover_path: String,
    pub preview_path: String,
}

impl Template {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn name(&self) -> &str {
        &self.manifest.name
    }

    pub fn folder_path(&self, root: &Path) -> PathBuf {
        root.join(&self.folder)
    }

    pub fn variable(&self, id: &str) -> Option<&TemplateVariable> {
        self.manifest
            .variables
            .iter()
            .find(|variable| variable.id == id)
    }

    pub fn defaults(&self) -> BTreeMap<String, Value> {
        self.manifest
            .variables
            .iter()
            .map(|variable| (variable.id.clone(), variable.default_value()))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateFailure {
    pub folder: String,
    pub reason: String,
}

#[derive(Clone, Debug, Default)]
pub struct TemplateCatalog {
    pub templates: Vec<Template>,
    pub failures: Vec<TemplateFailure>,
    pub root: PathBuf,
}

impl TemplateCatalog {
    pub fn find(&self, id: &str) -> Option<&Template> {
        self.templates.iter().find(|template| template.id() == id)
    }
}

pub fn templates_dir(app_resources: &Path) -> PathBuf {
    app_resources.join("templates")
}

fn is_valid_slug(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
        && !value.starts_with('-')
        && !value.ends_with('-')
}

fn is_valid_variable_id(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_lowercase())
        && value
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
}

fn is_valid_uid(uid: &str) -> bool {
    let Some((owner, name)) = uid.split_once('/') else {
        return false;
    };
    !name.is_empty() && !name.contains('/') && is_valid_slug(owner) && is_valid_slug(name)
}

fn is_safe_relative_path(value: &str) -> bool {
    if value.trim().is_empty() {
        return false;
    }
    let path = Path::new(value);
    if path.is_absolute() {
        return false;
    }
    for component in path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            _ => return false,
        }
    }
    true
}

fn html_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn attr_escape_single_quoted(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '\'' => out.push_str("&#39;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_text(value: &str) -> String {
    html_escape(value)
}

fn expected_html_type(variable: &TemplateVariable) -> &'static str {
    match variable.kind {
        TemplateVariableType::Text | TemplateVariableType::Longtext | TemplateVariableType::Url => {
            "string"
        }
        TemplateVariableType::Color => "color",
        TemplateVariableType::Number => "number",
        TemplateVariableType::Boolean => "boolean",
        TemplateVariableType::Enum => "enum",
        TemplateVariableType::Media => match variable.media_kind() {
            MediaKind::Image => "image",
            MediaKind::Video => "string",
        },
    }
}

fn html_declaration(variable: &TemplateVariable, value: &Value) -> Value {
    let mut object = serde_json::Map::new();
    object.insert("id".into(), json!(variable.id));
    object.insert("type".into(), json!(expected_html_type(variable)));
    object.insert("label".into(), json!(variable.label));
    object.insert("default".into(), value.clone());
    if let Some(placeholder) = &variable.placeholder {
        object.insert("placeholder".into(), json!(placeholder));
    }
    if let Some(max_length) = variable.max_length {
        object.insert("maxLength".into(), json!(max_length));
    }
    if let Some(min) = variable.min {
        object.insert("min".into(), json!(min));
    }
    if let Some(max) = variable.max {
        object.insert("max".into(), json!(max));
    }
    if let Some(step) = variable.step {
        object.insert("step".into(), json!(step));
    }
    if let Some(unit) = &variable.unit {
        object.insert("unit".into(), json!(unit));
    }
    if variable.kind == TemplateVariableType::Enum {
        object.insert(
            "options".into(),
            serde_json::to_value(&variable.options).unwrap_or(Value::Null),
        );
    }
    Value::Object(object)
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct HtmlDeclaration {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    default: Value,
    #[serde(default)]
    options: Vec<TemplateOption>,
}

fn parse_html_declarations(html: &str) -> Result<Vec<HtmlDeclaration>, String> {
    let document = scraper::Html::parse_document(html);
    let root = document.root_element();
    let attribute = root
        .attr("data-composition-variables")
        .ok_or_else(|| "index.html root has no data-composition-variables attribute".to_string())?;
    let declarations: Vec<HtmlDeclaration> = serde_json::from_str(attribute)
        .map_err(|error| format!("data-composition-variables is not valid JSON: {error}"))?;
    Ok(declarations)
}

fn validate_media_default(
    folder: &Path,
    variable: &TemplateVariable,
    value: &Value,
) -> Result<(), String> {
    let Some(text) = value.as_str() else {
        return Err(format!(
            "variable '{}' media default must be a string path",
            variable.id
        ));
    };
    if text.is_empty() {
        if variable.required {
            return Err(format!(
                "required media variable '{}' needs a default placeholder",
                variable.id
            ));
        }
        return Ok(());
    }
    if !is_safe_relative_path(text) {
        return Err(format!(
            "variable '{}' default path must be relative: {text}",
            variable.id
        ));
    }
    let path = folder.join(text);
    if !path.is_file() {
        return Err(format!(
            "variable '{}' default media is missing: {text}",
            variable.id
        ));
    }
    check_extension(variable, &path)?;
    let size = fs::metadata(&path)
        .map_err(|error| error.to_string())?
        .len();
    if size > variable.max_media_bytes() {
        return Err(format!(
            "variable '{}' default media is {} bytes (max {})",
            variable.id,
            size,
            variable.max_media_bytes()
        ));
    }
    Ok(())
}

fn check_extension(variable: &TemplateVariable, path: &Path) -> Result<(), String> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    let allowed = variable.allowed_extensions();
    if !allowed.iter().any(|item| item == &extension) {
        return Err(format!(
            "variable '{}' expects {} ({}) but got .{}",
            variable.id,
            variable.media_kind().label(),
            allowed.join(", "),
            extension
        ));
    }
    Ok(())
}

fn validate_variable_default(variable: &TemplateVariable) -> Result<(), String> {
    if !is_valid_variable_id(&variable.id) {
        return Err(format!(
            "variable id must be lowercase letters, digits, underscores or hyphens and start with a letter (got {:?})",
            variable.id
        ));
    }
    if variable.label.trim().is_empty() {
        return Err(format!("variable '{}' needs a label", variable.id));
    }
    let Some(default) = &variable.default else {
        return Err(format!(
            "variable '{}' needs a default value (HyperFrames requires a declaration default)",
            variable.id
        ));
    };
    if default.is_null() {
        return Err(format!(
            "variable '{}' default may not be null",
            variable.id
        ));
    }
    match variable.kind {
        TemplateVariableType::Text => {
            let Some(text) = default.as_str() else {
                return Err(format!("variable '{}' default must be text", variable.id));
            };
            if variable.max_length.is_none() && text.chars().count() > MAX_TEXT_LENGTH {
                return Err(format!("variable '{}' default is too long", variable.id));
            }
        }
        TemplateVariableType::Longtext => {
            let Some(text) = default.as_str() else {
                return Err(format!("variable '{}' default must be text", variable.id));
            };
            if variable.max_length.is_none() && text.chars().count() > MAX_LONGTEXT_LENGTH {
                return Err(format!("variable '{}' default is too long", variable.id));
            }
        }
        TemplateVariableType::Color => {
            let Some(text) = default.as_str() else {
                return Err(format!(
                    "variable '{}' default must be a color",
                    variable.id
                ));
            };
            if normalize_color(text).is_none() {
                return Err(format!(
                    "variable '{}' default must be #RRGGBB (got {text:?})",
                    variable.id
                ));
            }
        }
        TemplateVariableType::Url => {
            if !default.is_string() {
                return Err(format!(
                    "variable '{}' default must be a URL string",
                    variable.id
                ));
            }
        }
        TemplateVariableType::Number => {
            if default.as_f64().is_none() {
                return Err(format!(
                    "variable '{}' default must be a number",
                    variable.id
                ));
            }
        }
        TemplateVariableType::Boolean => {
            if !default.is_boolean() {
                return Err(format!(
                    "variable '{}' default must be a boolean",
                    variable.id
                ));
            }
        }
        TemplateVariableType::Enum => {
            let Some(text) = default.as_str() else {
                return Err(format!(
                    "variable '{}' default must be an option value",
                    variable.id
                ));
            };
            if variable.options.is_empty()
                || !variable.options.iter().any(|option| option.value == text)
            {
                return Err(format!(
                    "variable '{}' default {text:?} is not one of the declared options",
                    variable.id
                ));
            }
        }
        TemplateVariableType::Media => {
            if !default.is_string() {
                return Err(format!(
                    "variable '{}' default must be a relative media path",
                    variable.id
                ));
            }
        }
    }
    Ok(())
}

fn normalize_color(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.len() == 7
        && trimmed.starts_with('#')
        && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        Some(trimmed.to_ascii_uppercase())
    } else {
        None
    }
}

fn check_no_symlinks(root: &Path) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    let mut count = 0usize;
    while let Some(dir) = stack.pop() {
        let entries = fs::read_dir(&dir).map_err(|error| CoreError::io(&dir, error).to_string())?;
        for entry in entries {
            let entry = entry.map_err(|error| CoreError::io(&dir, error).to_string())?;
            count += 1;
            if count > 5000 {
                return Err("template contains too many files".into());
            }
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|error| CoreError::io(&path, error).to_string())?;
            if file_type.is_symlink() {
                return Err(format!(
                    "template may not contain symlinks: {}",
                    path.display()
                ));
            }
            if file_type.is_dir() {
                stack.push(path);
            }
        }
    }
    Ok(())
}

fn validate_manifest(
    folder: &Path,
    manifest: &TemplateManifest,
) -> Result<Vec<HtmlDeclaration>, String> {
    if manifest.schema_version != TEMPLATE_SCHEMA_VERSION {
        return Err(format!(
            "unsupported template schemaVersion {} (expected {TEMPLATE_SCHEMA_VERSION})",
            manifest.schema_version
        ));
    }
    if !is_valid_slug(&manifest.id) {
        return Err(format!("invalid template id {:?}", manifest.id));
    }
    let folder_name = folder
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    if manifest.id != folder_name {
        return Err(format!(
            "template id '{}' does not match folder '{}'",
            manifest.id, folder_name
        ));
    }
    if manifest.name.trim().is_empty() {
        return Err("template name is required".into());
    }
    if manifest.tagline.trim().is_empty() {
        return Err("template tagline is required".into());
    }
    if manifest.description.trim().is_empty() {
        return Err("template description is required".into());
    }
    if manifest.version.trim().is_empty() {
        return Err("template version is required".into());
    }
    if !is_supported_fps(manifest.fps) {
        return Err(format!(
            "unsupported fps {} (expected 24, 30 or 60)",
            manifest.fps
        ));
    }
    validate_duration(manifest.duration).map_err(|error| error.to_string())?;
    if manifest.prompt.trim().is_empty() {
        return Err("template prompt is required".into());
    }
    for skill in &manifest.required_skills {
        if !is_valid_uid(skill) {
            return Err(format!("invalid required skill id: {skill}"));
        }
    }
    for (label, relative) in [("cover", &manifest.cover), ("preview", &manifest.preview)] {
        if !is_safe_relative_path(relative) {
            return Err(format!(
                "template {label} path must be relative: {relative}"
            ));
        }
        if !folder.join(relative).is_file() {
            return Err(format!("template {label} is missing: {relative}"));
        }
    }
    if !folder.join("index.html").is_file() {
        return Err("template index.html is missing".into());
    }
    if !folder.join("design.md").is_file() {
        return Err("template design.md is missing".into());
    }
    check_no_symlinks(folder)?;
    let mut seen = BTreeSet::new();
    for variable in &manifest.variables {
        if !seen.insert(variable.id.clone()) {
            return Err(format!("duplicate variable id '{}'", variable.id));
        }
        validate_variable_default(variable)?;
        if variable.kind == TemplateVariableType::Media
            && let Some(default) = &variable.default
        {
            validate_media_default(folder, variable, default)?;
        }
        if variable.kind != TemplateVariableType::Media && variable.media_kind.is_some() {
            return Err(format!(
                "variable '{}' has mediaKind but type is {}",
                variable.id,
                variable.kind.label()
            ));
        }
        if variable.kind == TemplateVariableType::Media
            && variable.options.is_empty()
            && !variable.accept.is_empty()
        {
            // accept handled by check_extension
        }
    }
    if manifest.variables.is_empty() {
        return Err("template needs at least one variable".into());
    }
    let html = fs::read_to_string(folder.join("index.html"))
        .map_err(|error| CoreError::io(folder.join("index.html"), error).to_string())?;
    let declarations = parse_html_declarations(&html)?;
    if declarations.len() != manifest.variables.len() {
        return Err(format!(
            "index.html declares {} variables but template.json declares {}",
            declarations.len(),
            manifest.variables.len()
        ));
    }
    for variable in &manifest.variables {
        let Some(declaration) = declarations.iter().find(|item| item.id == variable.id) else {
            return Err(format!(
                "index.html data-composition-variables is missing '{}'",
                variable.id
            ));
        };
        let expected = expected_html_type(variable);
        if declaration.kind != expected {
            return Err(format!(
                "variable '{}' maps to HTML type '{}' but index.html declares '{}'",
                variable.id, expected, declaration.kind
            ));
        }
        let expected_default = variable.default_value();
        if declaration.default != expected_default {
            return Err(format!(
                "variable '{}' default differs between template.json ({expected_default}) and index.html ({})",
                variable.id, declaration.default
            ));
        }
        if variable.kind == TemplateVariableType::Enum {
            let html_values: Vec<&str> = declaration
                .options
                .iter()
                .map(|option| option.value.as_str())
                .collect();
            let manifest_values: Vec<&str> = variable
                .options
                .iter()
                .map(|option| option.value.as_str())
                .collect();
            if html_values != manifest_values {
                return Err(format!(
                    "variable '{}' enum options differ between template.json and index.html",
                    variable.id
                ));
            }
        }
    }
    for declaration in &declarations {
        if !manifest
            .variables
            .iter()
            .any(|variable| variable.id == declaration.id)
        {
            return Err(format!(
                "index.html declares variable '{}' missing from template.json",
                declaration.id
            ));
        }
    }
    Ok(declarations)
}

/// Loads every bundled template under `<resources>/templates`. Invalid templates are reported
/// as failures while valid ones remain usable.
pub fn load_templates(app_resources: &Path) -> TemplateCatalog {
    let root = templates_dir(app_resources);
    let mut templates = Vec::new();
    let mut failures = Vec::new();
    let entries = match fs::read_dir(&root) {
        Ok(entries) => entries,
        Err(_) => {
            return TemplateCatalog {
                templates,
                failures,
                root,
            };
        }
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .filter(|path| {
            !path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with('.'))
        })
        .collect();
    folders.sort();
    for folder in folders {
        let folder_name = folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("template")
            .to_string();
        match load_template_folder(&folder) {
            Ok(template) => templates.push(template),
            Err(reason) => failures.push(TemplateFailure {
                folder: folder_name,
                reason,
            }),
        }
    }
    templates.sort_by(|left, right| left.id().cmp(right.id()));
    TemplateCatalog {
        templates,
        failures,
        root,
    }
}

pub fn load_template_folder(folder: &Path) -> Result<Template, String> {
    let manifest_path = folder.join("template.json");
    let text = fs::read_to_string(&manifest_path)
        .map_err(|error| format!("could not read template.json: {error}"))?;
    let manifest: TemplateManifest =
        serde_json::from_str(&text).map_err(|error| format!("invalid template.json: {error}"))?;
    validate_manifest(folder, &manifest)?;
    let folder_name = folder
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .to_string();
    Ok(Template {
        cover_path: folder.join(&manifest.cover).display().to_string(),
        preview_path: folder.join(&manifest.preview).display().to_string(),
        folder: folder_name,
        manifest,
    })
}

/// Finds a template by id under the app resources templates directory.
pub fn find_template(app_resources: &Path, id: &str) -> CoreResult<Template> {
    let folder = templates_dir(app_resources).join(id);
    if !folder.is_dir() {
        return Err(CoreError::Template(format!("template not found: {id}")));
    }
    load_template_folder(&folder).map_err(CoreError::Template)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FieldError {
    pub variable_id: String,
    pub code: String,
    pub message: String,
}

impl FieldError {
    pub fn new(
        variable_id: impl Into<String>,
        code: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            variable_id: variable_id.into(),
            code: code.into(),
            message: message.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedMedia {
    pub variable_id: String,
    /// Present when the user picked a replacement media file that must be copied.
    pub source: Option<PathBuf>,
    pub relative_path: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTemplateValues {
    pub values: BTreeMap<String, Value>,
    pub media: Vec<ResolvedMedia>,
}

fn validate_text_value(
    variable: &TemplateVariable,
    raw: &Value,
    multiline: bool,
) -> Result<Value, FieldError> {
    let Some(text) = raw.as_str() else {
        return Err(FieldError::new(
            &variable.id,
            "invalid_type",
            format!("{} must be text", variable.label),
        ));
    };
    let trimmed = text.trim();
    if trimmed.is_empty() {
        if variable.required {
            return Err(FieldError::new(
                &variable.id,
                "required",
                format!("{} is required", variable.label),
            ));
        }
        return Ok(Value::String(String::new()));
    }
    let limit = variable.max_length.unwrap_or(if multiline {
        MAX_LONGTEXT_LENGTH
    } else {
        MAX_TEXT_LENGTH
    });
    let count = trimmed.chars().count();
    if count > limit {
        return Err(FieldError::new(
            &variable.id,
            "too_long",
            format!("{} must be at most {limit} characters", variable.label),
        ));
    }
    if !multiline && (trimmed.contains('\n') || trimmed.contains('\r')) {
        return Err(FieldError::new(
            &variable.id,
            "single_line",
            format!("{} must be a single line", variable.label),
        ));
    }
    for ch in trimmed.chars() {
        if ch.is_control() && !(multiline && matches!(ch, '\n' | '\t')) {
            return Err(FieldError::new(
                &variable.id,
                "invalid_characters",
                format!("{} contains unsupported control characters", variable.label),
            ));
        }
    }
    Ok(Value::String(trimmed.to_string()))
}

fn resolve_media_relative(
    variable: &TemplateVariable,
    source: &Path,
) -> Result<(String, String), FieldError> {
    let metadata = fs::metadata(source).map_err(|error| {
        FieldError::new(
            &variable.id,
            "media_unreadable",
            format!("{} file could not be read: {error}", variable.label),
        )
    })?;
    if !metadata.is_file() {
        return Err(FieldError::new(
            &variable.id,
            "media_not_file",
            format!("{} must be a file", variable.label),
        ));
    }
    if metadata.len() > variable.max_media_bytes() {
        return Err(FieldError::new(
            &variable.id,
            "media_too_large",
            format!(
                "{} is {:.1} MB (max {:.1} MB)",
                variable.label,
                metadata.len() as f64 / (1024.0 * 1024.0),
                variable.max_media_bytes() as f64 / (1024.0 * 1024.0)
            ),
        ));
    }
    check_extension(variable, source)
        .map_err(|message| FieldError::new(&variable.id, "media_type", message))?;
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .unwrap_or_default();
    let stem: String = source
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("media")
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .chars()
        .take(32)
        .collect();
    let stem = if stem.is_empty() {
        "media".to_string()
    } else {
        stem
    };
    let mut hasher = Sha256::new();
    let mut file = fs::File::open(source).map_err(|error| {
        FieldError::new(
            &variable.id,
            "media_unreadable",
            format!("{}: {error}", variable.label),
        )
    })?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| {
            FieldError::new(
                &variable.id,
                "media_unreadable",
                format!("{}: {error}", variable.label),
            )
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = format!("{:x}", hasher.finalize());
    let relative = format!(
        "assets/template/{}-{}-{}.{}",
        variable.id,
        stem,
        &digest[..8],
        extension
    );
    Ok((relative, extension))
}

/// Validates all values and resolves defaults/media paths. Empty optional text stays empty;
/// empty optional media falls back to the manifest default placeholder.
pub fn resolve_template_values(
    template: &TemplateManifest,
    input: &BTreeMap<String, Value>,
    media_sources: &BTreeMap<String, PathBuf>,
) -> Result<ResolvedTemplateValues, Vec<FieldError>> {
    let mut errors = Vec::new();
    let mut values = BTreeMap::new();
    let mut media = Vec::new();
    for variable in &template.variables {
        let raw = input
            .get(&variable.id)
            .cloned()
            .unwrap_or_else(|| variable.default_value());
        let result: Result<(), FieldError> = match variable.kind {
            TemplateVariableType::Text => validate_text_value(variable, &raw, false).map(|value| {
                values.insert(variable.id.clone(), value);
            }),
            TemplateVariableType::Longtext => {
                validate_text_value(variable, &raw, true).map(|value| {
                    values.insert(variable.id.clone(), value);
                })
            }
            TemplateVariableType::Url => {
                validate_text_value(variable, &raw, false).and_then(|value| {
                    let text = value.as_str().unwrap_or_default().to_string();
                    if text.is_empty() {
                        values.insert(variable.id.clone(), Value::String(String::new()));
                        return Ok(());
                    }
                    if text.chars().count() > variable.max_length.unwrap_or(MAX_URL_LENGTH) {
                        return Err(FieldError::new(
                            &variable.id,
                            "too_long",
                            format!("{} is too long", variable.label),
                        ));
                    }
                    let parsed = Url::parse(&text).map_err(|_| {
                        FieldError::new(
                            &variable.id,
                            "invalid_url",
                            format!("{} must start with http:// or https://", variable.label),
                        )
                    })?;
                    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
                        return Err(FieldError::new(
                            &variable.id,
                            "invalid_url",
                            format!("{} must be an http(s) URL", variable.label),
                        ));
                    }
                    values.insert(variable.id.clone(), Value::String(text));
                    Ok(())
                })
            }
            TemplateVariableType::Color => match raw.as_str().and_then(normalize_color) {
                Some(color) => {
                    values.insert(variable.id.clone(), Value::String(color));
                    Ok(())
                }
                None => Err(FieldError::new(
                    &variable.id,
                    "invalid_color",
                    format!("{} must be a #RRGGBB color", variable.label),
                )),
            },
            TemplateVariableType::Number => match raw.as_f64() {
                None => Err(FieldError::new(
                    &variable.id,
                    "invalid_number",
                    format!("{} must be a number", variable.label),
                )),
                Some(number) => {
                    let mut problem = None;
                    if !number.is_finite() {
                        problem = Some("must be a finite number");
                    } else if variable.min.is_some_and(|min| number < min) {
                        problem = Some("is below the minimum");
                    } else if variable.max.is_some_and(|max| number > max) {
                        problem = Some("is above the maximum");
                    } else if let Some(step) = variable.step
                        && step > 0.0
                    {
                        let base = variable.min.unwrap_or(0.0);
                        let steps = (number - base) / step;
                        if (steps - steps.round()).abs() > 1e-6 {
                            problem = Some("does not match the allowed step");
                        }
                    }
                    match problem {
                        Some(problem) => Err(FieldError::new(
                            &variable.id,
                            "invalid_number",
                            format!("{} {problem}", variable.label),
                        )),
                        None => {
                            values.insert(variable.id.clone(), json!(number));
                            Ok(())
                        }
                    }
                }
            },
            TemplateVariableType::Boolean => match raw.as_bool() {
                Some(value) => {
                    values.insert(variable.id.clone(), Value::Bool(value));
                    Ok(())
                }
                None => Err(FieldError::new(
                    &variable.id,
                    "invalid_boolean",
                    format!("{} must be true or false", variable.label),
                )),
            },
            TemplateVariableType::Enum => match raw.as_str() {
                Some(text) if variable.options.iter().any(|option| option.value == text) => {
                    values.insert(variable.id.clone(), Value::String(text.to_string()));
                    Ok(())
                }
                _ => Err(FieldError::new(
                    &variable.id,
                    "invalid_option",
                    format!(
                        "{} must be one of: {}",
                        variable.label,
                        variable
                            .options
                            .iter()
                            .map(|option| option.value.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )),
            },
            TemplateVariableType::Media => {
                if let Some(source) = media_sources.get(&variable.id) {
                    resolve_media_relative(variable, source).map(|(relative, _)| {
                        values.insert(variable.id.clone(), Value::String(relative.clone()));
                        media.push(ResolvedMedia {
                            variable_id: variable.id.clone(),
                            source: Some(source.clone()),
                            relative_path: relative,
                        });
                    })
                } else {
                    let text = raw.as_str().map(str::trim).unwrap_or_default().to_string();
                    if text.is_empty() {
                        if variable.required {
                            Err(FieldError::new(
                                &variable.id,
                                "required",
                                format!(
                                    "Choose a {} for {}",
                                    variable.media_kind().label(),
                                    variable.label
                                ),
                            ))
                        } else {
                            let default = variable.default_value();
                            let default_text = default.as_str().unwrap_or_default().to_string();
                            values.insert(variable.id.clone(), Value::String(default_text));
                            Ok(())
                        }
                    } else if !is_safe_relative_path(&text) {
                        Err(FieldError::new(
                            &variable.id,
                            "invalid_path",
                            format!("{} path must be relative", variable.label),
                        ))
                    } else {
                        values.insert(variable.id.clone(), Value::String(text));
                        media.push(ResolvedMedia {
                            variable_id: variable.id.clone(),
                            source: None,
                            relative_path: values
                                .get(&variable.id)
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                        });
                        Ok(())
                    }
                }
            }
        };
        if let Err(error) = result {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(ResolvedTemplateValues { values, media })
    } else {
        Err(errors)
    }
}

pub fn validate_template_values(
    template: &Template,
    input: &BTreeMap<String, Value>,
    media_sources: &BTreeMap<String, PathBuf>,
) -> Result<ResolvedTemplateValues, Vec<FieldError>> {
    resolve_template_values(&template.manifest, input, media_sources)
}

pub fn format_value(variable: &TemplateVariable, value: &Value) -> String {
    match variable.kind {
        TemplateVariableType::Boolean => match value.as_bool() {
            Some(true) => "Yes".into(),
            Some(false) => "No".into(),
            None => value.to_string(),
        },
        TemplateVariableType::Enum => {
            let text = value.as_str().unwrap_or_default();
            variable
                .options
                .iter()
                .find(|option| option.value == text)
                .map(|option| option.label.clone())
                .unwrap_or_else(|| text.to_string())
        }
        TemplateVariableType::Media => {
            let text = value.as_str().unwrap_or_default();
            if text.is_empty() {
                "(none)".into()
            } else {
                text.to_string()
            }
        }
        _ => match value {
            Value::String(text) if text.is_empty() => "(empty)".into(),
            Value::String(text) => text.clone(),
            other => other.to_string(),
        },
    }
}

pub fn format_value_for_context(value: &str) -> String {
    let single_line = value
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" / ");
    let count = single_line.chars().count();
    if count > 280 {
        let prefix: String = single_line.chars().take(277).collect();
        format!("{prefix}…")
    } else {
        single_line
    }
}

// ---------------------------------------------------------------------------
// Safe HTML variable application
// ---------------------------------------------------------------------------

fn find_tag_end(html: &str, start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut index = start;
    let mut quote: Option<u8> = None;
    while index < bytes.len() {
        let byte = bytes[index];
        if let Some(active) = quote {
            if byte == active {
                quote = None;
            }
        } else if byte == b'"' || byte == b'\'' {
            quote = Some(byte);
        } else if byte == b'>' {
            return Some(index + 1);
        }
        index += 1;
    }
    None
}

fn attr_value_span(tag: &str, name: &str) -> Option<(usize, usize)> {
    let lower = tag.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let name_bytes = name.to_ascii_lowercase().into_bytes();
    let mut index = 0usize;
    while let Some(found) = lower[index..].find(std::str::from_utf8(&name_bytes).ok()?) {
        let start = index + found;
        index = start + name_bytes.len();
        let before_ok =
            start == 0 || bytes[start - 1].is_ascii_whitespace() || bytes[start - 1] == b'<';
        let after = start + name_bytes.len();
        if !before_ok {
            continue;
        }
        let mut cursor = after;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() || bytes[cursor] != b'=' {
            continue;
        }
        cursor += 1;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            return None;
        }
        let quote = bytes[cursor];
        if quote == b'"' || quote == b'\'' {
            let value_start = cursor + 1;
            let value_end = tag[value_start..].find(quote as char)? + value_start;
            return Some((value_start, value_end));
        }
        let value_start = cursor;
        let mut value_end = value_start;
        while value_end < bytes.len()
            && !bytes[value_end].is_ascii_whitespace()
            && bytes[value_end] != b'>'
        {
            value_end += 1;
        }
        return Some((value_start, value_end));
    }
    None
}

fn tag_name(tag: &str) -> Option<String> {
    let rest = tag.strip_prefix('<')?.trim_start();
    if rest.starts_with('/') || rest.starts_with('!') || rest.starts_with('?') {
        return None;
    }
    let name: String = rest
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name.to_ascii_lowercase())
    }
}

struct Replacement {
    start: usize,
    end: usize,
    text: String,
}

fn apply_replacements(mut html: String, mut replacements: Vec<Replacement>) -> String {
    replacements.sort_by_key(|replacement| std::cmp::Reverse(replacement.start));
    for replacement in replacements {
        if replacement.start <= replacement.end && replacement.end <= html.len() {
            html.replace_range(replacement.start..replacement.end, &replacement.text);
        }
    }
    html
}

/// Rewrites the root `data-composition-variables` defaults, `data-var-src` fallback `src`
/// attributes and simple `data-var-text` fallback text. Values are escaped; arbitrary raw
/// interpolation into markup never happens.
pub fn apply_template_values(
    html: &str,
    manifest: &TemplateManifest,
    values: &BTreeMap<String, Value>,
) -> String {
    let declarations: Vec<Value> = manifest
        .variables
        .iter()
        .map(|variable| {
            let value = values
                .get(&variable.id)
                .cloned()
                .unwrap_or_else(|| variable.default_value());
            html_declaration(variable, &value)
        })
        .collect();
    let json = serde_json::to_string(&declarations).unwrap_or_else(|_| "[]".into());
    let escaped_json = attr_escape_single_quoted(&json);
    let mut replacements: Vec<Replacement> = Vec::new();

    // Root html tag attribute.
    if let Some(html_start) = html.find("<html")
        && let Some(tag_end) = find_tag_end(html, html_start)
    {
        let tag = &html[html_start..tag_end];
        if let Some((start, end)) = attr_value_span(tag, "data-composition-variables") {
            replacements.push(Replacement {
                start: html_start + start,
                end: html_start + end,
                text: escaped_json.clone(),
            });
        }
    }

    let mut cursor = 0usize;
    while let Some(open) = html[cursor..].find('<') {
        let tag_start = cursor + open;
        if html[tag_start..].starts_with("<!--") {
            if let Some(end) = html[tag_start..].find("-->") {
                cursor = tag_start + end + 3;
                continue;
            }
            break;
        }
        let Some(tag_end) = find_tag_end(html, tag_start) else {
            break;
        };
        let tag = &html[tag_start..tag_end];
        let name = tag_name(tag);
        if let Some(name) = &name {
            if name == "script" || name == "style" {
                if let Some(close_offset) = html[tag_end..].find(&format!("</{name}")) {
                    cursor = tag_end + close_offset + name.len() + 2;
                    continue;
                }
                break;
            }
            if let Some((id_start, id_end)) = attr_value_span(tag, "data-var-src") {
                let id = html[tag_start + id_start..tag_start + id_end].to_string();
                if let Some(variable) = manifest.variables.iter().find(|item| item.id == id)
                    && let Some(value) = values.get(&variable.id).and_then(Value::as_str)
                    && let Some((src_start, src_end)) = attr_value_span(tag, "src")
                {
                    let quote = html.as_bytes()[tag_start + src_start - 1] as char;
                    let text = if quote == '\'' {
                        attr_escape_single_quoted(value)
                    } else {
                        html_escape(value)
                    };
                    replacements.push(Replacement {
                        start: tag_start + src_start,
                        end: tag_start + src_end,
                        text,
                    });
                }
            }
            if let Some((id_start, id_end)) = attr_value_span(tag, "data-var-text") {
                let id = html[tag_start + id_start..tag_start + id_end].to_string();
                if let Some(variable) = manifest.variables.iter().find(|item| item.id == id)
                    && matches!(
                        variable.kind,
                        TemplateVariableType::Text
                            | TemplateVariableType::Longtext
                            | TemplateVariableType::Url
                    )
                    && let Some(value) = values.get(&variable.id).and_then(Value::as_str)
                {
                    let close = format!("</{name}>");
                    if let Some(close_offset) = html[tag_end..].find(&close) {
                        let content_start = tag_end;
                        let content_end = tag_end + close_offset;
                        if !html[content_start..content_end].contains('<') {
                            replacements.push(Replacement {
                                start: content_start,
                                end: content_end,
                                text: escape_text(value),
                            });
                        }
                    }
                }
            }
        }
        cursor = tag_end;
    }
    apply_replacements(html.to_string(), replacements)
}

// ---------------------------------------------------------------------------
// Template project record and AGENTS/design generation
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateRecordVariable {
    pub id: String,
    pub label: String,
    pub kind: TemplateVariableType,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateProjectRecord {
    pub schema_version: u32,
    pub template_id: String,
    pub template_name: String,
    pub template_version: String,
    pub prompt: String,
    pub variables: Vec<TemplateRecordVariable>,
    pub applied_at: String,
}

impl TemplateProjectRecord {
    pub fn values_map(&self) -> BTreeMap<String, Value> {
        self.variables
            .iter()
            .map(|variable| (variable.id.clone(), variable.value.clone()))
            .collect()
    }
}

pub fn template_record_path(project_dir: &Path) -> PathBuf {
    project_dir.join(".framekit").join("template.json")
}

pub fn load_template_record(project_dir: &Path) -> Option<TemplateProjectRecord> {
    let text = fs::read_to_string(template_record_path(project_dir)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn write_template_record(project_dir: &Path, record: &TemplateProjectRecord) -> CoreResult<()> {
    let path = template_record_path(project_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
    }
    let bytes = serde_json::to_vec_pretty(record).map_err(|error| CoreError::json(&path, error))?;
    write_atomic(&path, &bytes)
}

fn markdown_value(value: &str) -> String {
    let mut lines = value.lines();
    let Some(first) = lines.next() else {
        return "(empty)".into();
    };
    let mut out = first.replace('`', "'");
    for line in lines {
        out.push_str("\n  ");
        out.push_str(&line.replace('`', "'"));
    }
    out
}

pub fn render_template_agents_md(
    meta: &ProjectMeta,
    manifest: &TemplateManifest,
    record: &TemplateProjectRecord,
) -> String {
    let (width, height) = meta.resolution();
    let mut out = String::new();
    out.push_str(&format!(
        "# {} — project brief for coding agents\n\n",
        meta.name
    ));
    out.push_str(
        "You are working inside a **Framekit** project created from a bundled video template.\n\n",
    );
    out.push_str("## Template\n\n");
    out.push_str(&format!(
        "- Template: **{}** (`{}` v{})\n- Canvas: {}×{} · {} fps · {} s\n- Aspect: {}\n- Composition root: `index.html`\n- Values record: `.framekit/template.json`\n\n",
        manifest.name,
        manifest.id,
        manifest.version,
        width,
        height,
        meta.fps,
        crate::scaffold::format_duration(meta.duration),
        meta.aspect
    ));
    out.push_str("## Template values\n\n");
    out.push_str("These values were chosen when the project was created. **Preserve them unless the user asks to change them.** If you change a value, update both the root `data-composition-variables` declarations/fallbacks in `index.html` and `.framekit/template.json` so they stay in sync.\n\n");
    for variable in &record.variables {
        let formatted = match manifest
            .variables
            .iter()
            .find(|item| item.id == variable.id)
        {
            Some(definition) => format_value(definition, &variable.value),
            None => match &variable.value {
                Value::String(text) => text.clone(),
                other => other.to_string(),
            },
        };
        out.push_str(&format!(
            "- **{}** (`{}`, {}): {}\n",
            variable.label,
            variable.id,
            variable.kind.label(),
            markdown_value(&formatted)
        ));
    }
    out.push_str("\n## Starting prompt\n\n");
    out.push_str(manifest.prompt.trim());
    out.push_str("\n\n## Rules\n\n");
    out.push_str("- Load `framekit/hyperframes` and the relevant sibling skills before editing.\n");
    out.push_str("- Keep `index.html` deterministic and valid HyperFrames (`class=\"clip\"`, `data-start`, `data-duration`, paused GSAP timeline in `window.__timelines`).\n");
    out.push_str("- Keep template timing, motion system and visual hierarchy unless the user asks to restyle it.\n");
    out.push_str("- Stay offline: `framekit hf lint`, `framekit hf check`, `framekit look`, `framekit render`; never `npx` or remote assets.\n");
    out.push_str("- Keep media under `assets/` (template media in `assets/template/`), references in `references/`, never overwrite `design.md`, `AGENTS.md` or `.framekit/` unless asked.\n");
    out.push_str("- Validate with `framekit hf lint --json` and inspect frames with `framekit look` before claiming done.\n");
    out
}

// ---------------------------------------------------------------------------
// Clone
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct TemplateCloneRequest {
    pub name: String,
    pub values: BTreeMap<String, Value>,
    pub media: BTreeMap<String, PathBuf>,
}

#[derive(Clone, Debug)]
pub struct TemplateCloneResult {
    pub summary: ProjectSummary,
    pub record: TemplateProjectRecord,
    pub prompt: String,
}

const TEMPLATE_SKIP_TOP: &[&str] = &[
    "template.json",
    "cover.png",
    "preview.mp4",
    ".framekit",
    ".hyperframes",
    "node_modules",
];

fn copy_template_tree(source: &Path, dest: &Path, relative: &Path) -> CoreResult<()> {
    fs::create_dir_all(dest).map_err(|error| CoreError::io(dest, error))?;
    let entries = fs::read_dir(source).map_err(|error| CoreError::io(source, error))?;
    for entry in entries {
        let entry = entry.map_err(|error| CoreError::io(source, error))?;
        let name = entry.file_name();
        let rel = relative.join(&name);
        if !relative.as_os_str().is_empty() {
            // Only top-level manifest/preview files are skipped.
        } else if TEMPLATE_SKIP_TOP
            .iter()
            .any(|skipped| name.to_string_lossy() == *skipped)
        {
            continue;
        }
        let from = entry.path();
        let to = dest.join(&name);
        let file_type = entry
            .file_type()
            .map_err(|error| CoreError::io(&from, error))?;
        if file_type.is_symlink() {
            return Err(CoreError::Template(format!(
                "template may not contain symlinks: {}",
                from.display()
            )));
        }
        if file_type.is_dir() {
            copy_template_tree(&from, &to, &rel)?;
        } else if file_type.is_file() {
            fs::copy(&from, &to).map_err(|error| CoreError::io(&to, error))?;
        }
    }
    Ok(())
}

impl ProjectStore {
    /// Clones a bundled template into a new project, validates/applies values, copies chosen
    /// media and writes template metadata/AGENTS.md. The source template folder is never modified.
    pub fn create_from_template(
        &self,
        template: &Template,
        request: TemplateCloneRequest,
    ) -> CoreResult<TemplateCloneResult> {
        self.ensure_dirs()?;
        let manifest = &template.manifest;
        let resolved = resolve_template_values(manifest, &request.values, &request.media).map_err(
            |errors| {
                let message = errors
                    .iter()
                    .map(|error| error.message.clone())
                    .collect::<Vec<_>>()
                    .join("; ");
                CoreError::Template(message)
            },
        )?;
        let name_input = if request.name.trim().is_empty() {
            manifest.name.clone()
        } else {
            request.name.clone()
        };
        let name = normalize_display_name(&name_input)?;
        let slug = slugify(&name);
        let dir = self.reserve_project_dir(&slug)?;
        let source_root = Path::new(&template.cover_path)
            .parent()
            .ok_or_else(|| CoreError::Template("template folder is missing".into()))?
            .to_path_buf();
        let result = (|| -> CoreResult<TemplateCloneResult> {
            let id = Uuid::new_v4().to_string();
            let mut meta =
                ProjectMeta::new(id, name, manifest.aspect, manifest.fps, manifest.duration)?;
            meta.slug = slug;
            meta.template = Some(ProjectTemplateRef {
                id: manifest.id.clone(),
                name: manifest.name.clone(),
                version: manifest.version.clone(),
            });
            copy_template_tree(&source_root, &dir, Path::new(""))?;
            for folder in [
                "compositions",
                "assets",
                "assets/vendor",
                "assets/template",
                "references",
                "renders",
                "preview",
                ".framekit/cache",
                ".framekit/sessions",
            ] {
                let path = dir.join(folder);
                fs::create_dir_all(&path).map_err(|error| CoreError::io(&path, error))?;
            }
            let gsap_path = dir.join("assets/vendor/gsap.min.js");
            fs::write(&gsap_path, GSAP_JS).map_err(|error| CoreError::io(&gsap_path, error))?;
            let notice_path = dir.join("assets/vendor/GSAP-LICENSE.txt");
            fs::write(&notice_path, GSAP_NOTICE)
                .map_err(|error| CoreError::io(&notice_path, error))?;

            for media in &resolved.media {
                if let Some(source) = &media.source {
                    let target = dir.join(&media.relative_path);
                    if let Some(parent) = target.parent() {
                        fs::create_dir_all(parent).map_err(|error| CoreError::io(parent, error))?;
                    }
                    fs::copy(source, &target).map_err(|error| CoreError::io(&target, error))?;
                }
            }

            let index_path = dir.join("index.html");
            let html = fs::read_to_string(&index_path)
                .map_err(|error| CoreError::io(&index_path, error))?;
            let rewritten = apply_template_values(&html, manifest, &resolved.values);
            fs::write(&index_path, rewritten).map_err(|error| CoreError::io(&index_path, error))?;

            let variables = manifest
                .variables
                .iter()
                .map(|variable| TemplateRecordVariable {
                    id: variable.id.clone(),
                    label: variable.label.clone(),
                    kind: variable.kind,
                    value: resolved
                        .values
                        .get(&variable.id)
                        .cloned()
                        .unwrap_or_else(|| variable.default_value()),
                })
                .collect();
            let record = TemplateProjectRecord {
                schema_version: TEMPLATE_RECORD_SCHEMA_VERSION,
                template_id: manifest.id.clone(),
                template_name: manifest.name.clone(),
                template_version: manifest.version.clone(),
                prompt: manifest.prompt.clone(),
                variables,
                applied_at: now_iso(),
            };
            write_template_record(&dir, &record)?;

            let design_source = source_root.join("design.md");
            if design_source.is_file() {
                fs::copy(&design_source, dir.join("design.md"))
                    .map_err(|error| CoreError::io(dir.join("design.md"), error))?;
            }
            let agents = render_template_agents_md(&meta, manifest, &record);
            fs::write(dir.join("AGENTS.md"), agents)
                .map_err(|error| CoreError::io(dir.join("AGENTS.md"), error))?;
            meta.save_in(&dir)?;
            Ok(TemplateCloneResult {
                summary: ProjectSummary::new(meta, dir.clone()),
                record,
                prompt: manifest.prompt.clone(),
            })
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&dir);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> TemplateManifest {
        TemplateManifest {
            id: "demo".into(),
            name: "Demo Template".into(),
            tagline: "A demo".into(),
            description: "A demo template".into(),
            version: "0.1.0".into(),
            duration: 6.0,
            prompt: "Customize this demo template.".into(),
            variables: vec![
                TemplateVariable {
                    id: "title".into(),
                    kind: TemplateVariableType::Text,
                    label: "Title".into(),
                    required: true,
                    default: Some(json!("Hello")),
                    ..TemplateVariable::default()
                },
                TemplateVariable {
                    id: "brand".into(),
                    kind: TemplateVariableType::Color,
                    label: "Brand".into(),
                    default: Some(json!("#F2633A")),
                    ..TemplateVariable::default()
                },
            ],
            ..TemplateManifest::default()
        }
    }

    #[test]
    fn html_rewrite_escapes_values_and_updates_src_and_text() {
        let manifest = manifest();
        let html = r##"<html data-composition-variables='[{"id":"title","type":"string","label":"Title","default":"Hello"},{"id":"brand","type":"color","label":"Brand","default":"#F2633A"}]'><body><h1 data-var-text="title">Hello</h1></body></html>"##;
        let values: BTreeMap<String, Value> = BTreeMap::from([
            ("title".into(), json!("A <script> & 'quote'")),
            ("brand".into(), json!("#123ABC")),
        ]);
        let out = apply_template_values(html, &manifest, &values);
        assert!(out.contains("A &lt;script&gt; &amp; &#39;quote&#39;"));
        assert!(!out.contains("<script>"));
        let declarations = parse_html_declarations(&out).unwrap();
        assert_eq!(declarations[0].default, json!("A <script> & 'quote'"));
        assert_eq!(declarations[1].default, json!("#123ABC"));
    }

    #[test]
    fn validation_reports_typed_errors() {
        let manifest = manifest();
        let mut input = BTreeMap::new();
        input.insert("title".into(), json!(""));
        input.insert("brand".into(), json!("red"));
        let errors = resolve_template_values(&manifest, &input, &BTreeMap::new()).unwrap_err();
        assert_eq!(errors.len(), 2);
        assert!(errors.iter().any(|error| error.code == "required"));
        assert!(errors.iter().any(|error| error.code == "invalid_color"));
    }
}
