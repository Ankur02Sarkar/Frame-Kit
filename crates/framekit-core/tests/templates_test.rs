use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use framekit_core::agent_context::{build_agent_context, diff_context, render_context_block};
use framekit_core::project::Aspect;
use framekit_core::skills::load_catalogue;
use framekit_core::store::ProjectStore;
use framekit_core::templates::{
    MediaKind, TemplateCloneRequest, TemplateManifest, TemplateOption, TemplateVariable,
    TemplateVariableType, apply_template_values, find_template, load_template_record,
    load_templates, resolve_template_values, write_template_record,
};
use serde_json::{Value, json};

fn app_resources() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/resources")
}

fn temp_dir(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "framekit-templates-{label}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&root).expect("temp dir");
    root
}

fn copy_tree(source: &Path, dest: &Path) {
    fs::create_dir_all(dest).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if from.is_dir() {
            copy_tree(&from, &to);
        } else {
            fs::copy(&from, &to).unwrap();
        }
    }
}

fn store(label: &str) -> (PathBuf, ProjectStore) {
    let root = temp_dir(label);
    let store = ProjectStore::new(root.join("data"), root.join("data/projects"));
    store.ensure_dirs().expect("dirs");
    (root, store)
}

#[test]
fn bundled_templates_validate_and_match_skills_and_html() {
    let resources = app_resources();
    let catalog = load_templates(&resources);
    assert!(
        catalog.failures.is_empty(),
        "template failures: {:?}",
        catalog.failures
    );
    let ids: Vec<&str> = catalog.templates.iter().map(|t| t.id()).collect();
    assert_eq!(
        ids,
        vec![
            "kinetic-title",
            "launch-promo",
            "list-explainer",
            "social-reel"
        ]
    );
    let data_dir = temp_dir("skills");
    let skills = load_catalogue(&data_dir, Some(&resources), None);
    assert!(
        skills.warnings.is_empty(),
        "skill warnings: {:?}",
        skills.warnings
    );
    for template in &catalog.templates {
        let manifest = &template.manifest;
        assert!(!manifest.variables.is_empty(), "{}", template.id());
        assert!(Path::new(&template.cover_path).is_file());
        assert!(Path::new(&template.preview_path).is_file());
        assert!(
            fs::metadata(&template.cover_path).unwrap().len() > 512,
            "{} cover looks empty",
            template.id()
        );
        assert!(
            fs::metadata(&template.preview_path).unwrap().len() > 1024,
            "{} preview looks empty",
            template.id()
        );
        assert!(
            manifest
                .required_skills
                .contains(&"framekit/core".to_string()),
            "{} must require framekit/core",
            template.id()
        );
        for skill in &manifest.required_skills {
            assert!(
                skills.by_uid(skill).is_some(),
                "{} requires missing skill {}",
                template.id(),
                skill
            );
        }
        let folder = catalog.root.join(&template.folder);
        assert!(folder.join("index.html").is_file());
        assert!(folder.join("design.md").is_file());
        assert!(folder.join("assets/vendor/gsap.min.js").is_file());
        assert!(folder.join("assets/fonts/Outfit-Variable.ttf").is_file());
        assert!(folder.join("assets/fonts/OFL-Outfit.txt").is_file());
        // No remote references in template source.
        let html = fs::read_to_string(folder.join("index.html")).unwrap();
        for needle in ["http://", "https://", "//cdn", "@import url(http"] {
            assert!(
                !html.contains(needle),
                "{} HTML contains remote reference {needle}",
                template.id()
            );
        }
    }

    let list = find_template(&resources, "list-explainer").unwrap();
    assert_eq!(list.manifest.aspect, Aspect::Landscape);
    assert_eq!(list.manifest.duration, 30.0);
    assert!(
        list.manifest
            .capabilities
            .iter()
            .any(|capability| capability.id == "tts" && !capability.required)
    );
    let reel = find_template(&resources, "social-reel").unwrap();
    assert_eq!(reel.manifest.aspect, Aspect::Portrait);
    assert_eq!(reel.manifest.fps, 30);
    assert!(
        reel.manifest
            .variables
            .iter()
            .any(|variable| variable.id == "broll"
                && variable.kind == TemplateVariableType::Media
                && variable.media_kind() == MediaKind::Video)
    );
}

#[test]
fn template_variable_types_validate_and_sanitize() {
    let manifest = TemplateManifest {
        variables: vec![
            TemplateVariable {
                id: "headline".into(),
                kind: TemplateVariableType::Text,
                label: "Headline".into(),
                required: true,
                default: Some(json!("Hello")),
                max_length: Some(24),
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "body".into(),
                kind: TemplateVariableType::Longtext,
                label: "Body".into(),
                default: Some(json!("line")),
                max_length: Some(80),
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "brand".into(),
                kind: TemplateVariableType::Color,
                label: "Brand".into(),
                default: Some(json!("#f2633a")),
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "speed".into(),
                kind: TemplateVariableType::Number,
                label: "Speed".into(),
                default: Some(json!(1.5)),
                min: Some(0.5),
                max: Some(2.0),
                step: Some(0.5),
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "show_logo".into(),
                kind: TemplateVariableType::Boolean,
                label: "Show logo".into(),
                default: Some(json!(true)),
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "motion".into(),
                kind: TemplateVariableType::Enum,
                label: "Motion".into(),
                default: Some(json!("sweep")),
                options: vec![
                    TemplateOption {
                        value: "sweep".into(),
                        label: "Sweep".into(),
                    },
                    TemplateOption {
                        value: "rise".into(),
                        label: "Rise".into(),
                    },
                ],
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "link".into(),
                kind: TemplateVariableType::Url,
                label: "Link".into(),
                default: Some(json!("")),
                ..TemplateVariable::default()
            },
            TemplateVariable {
                id: "shot".into(),
                kind: TemplateVariableType::Media,
                label: "Screenshot".into(),
                required: true,
                default: Some(json!("assets/template/default.png")),
                media_kind: Some(MediaKind::Image),
                accept: vec!["png".into()],
                max_bytes: Some(64),
                ..TemplateVariable::default()
            },
        ],
        ..TemplateManifest::default()
    };

    // Missing required headline + invalid color/url/number/enum all surface field errors.
    let defaults = resolve_template_values(&manifest, &BTreeMap::new(), &BTreeMap::new())
        .expect("all-default values validate");
    assert_eq!(defaults.values["brand"], json!("#F2633A"));
    let mut empty_headline = BTreeMap::new();
    empty_headline.insert("headline".to_string(), json!(""));
    let errors = resolve_template_values(&manifest, &empty_headline, &BTreeMap::new()).unwrap_err();
    assert_eq!(
        errors.len(),
        1,
        "defaults should otherwise validate: {errors:?}"
    );
    assert_eq!(errors[0].variable_id, "headline");

    let mut input = BTreeMap::new();
    input.insert("headline".into(), json!(""));
    input.insert("brand".into(), json!("orange"));
    input.insert("speed".into(), json!(7));
    input.insert("motion".into(), json!("spin"));
    input.insert("link".into(), json!("javascript:alert(1)"));
    input.insert("body".into(), json!("a\nb\nc"));
    let errors = resolve_template_values(&manifest, &input, &BTreeMap::new()).unwrap_err();
    let codes: Vec<&str> = errors.iter().map(|error| error.code.as_str()).collect();
    assert!(codes.contains(&"required"));
    assert!(codes.contains(&"invalid_color"));
    assert!(codes.contains(&"invalid_number"));
    assert!(codes.contains(&"invalid_option"));
    assert!(codes.contains(&"invalid_url"));

    // Control chars and overlong single-line text are rejected; multiline longtext survives.
    let mut input = BTreeMap::new();
    input.insert("headline".into(), json!("Hello\nWorld"));
    input.insert("body".into(), json!("line one\nline two"));
    input.insert("brand".into(), json!("#aabbcc"));
    input.insert("speed".into(), json!(1.5));
    input.insert("motion".into(), json!("rise"));
    input.insert("link".into(), json!("https://example.com"));
    input.insert("show_logo".into(), json!(false));
    input.insert("shot".into(), json!("assets/template/default.png"));
    let errors = resolve_template_values(&manifest, &input, &BTreeMap::new()).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "single_line");

    input.insert("headline".into(), json!("Hello & <world>"));
    let resolved = resolve_template_values(&manifest, &input, &BTreeMap::new()).unwrap();
    assert_eq!(resolved.values["brand"], json!("#AABBCC"));
    assert_eq!(resolved.values["body"], json!("line one\nline two"));
    assert_eq!(resolved.values["show_logo"], json!(false));

    // HTML escaping protects declarations and text fallbacks.
    let html = r##"<html data-composition-variables='[]'><body><h1 data-var-text="headline">Hello</h1><img id="shot" data-var-src="shot" src="assets/template/default.png"></body></html>"##;
    let rendered = apply_template_values(html, &manifest, &resolved.values);
    assert!(rendered.contains("Hello &amp; &lt;world&gt;"));
    assert!(!rendered.contains("&#39;"));
    assert!(!rendered.contains("<world>"));

    // Media validation: extension and size limits.
    let media_dir = temp_dir("media-checks");
    let wrong = media_dir.join("photo.gif");
    fs::write(&wrong, b"GIF89a").unwrap();
    let mut media = BTreeMap::new();
    media.insert("shot".to_string(), wrong);
    let errors = resolve_template_values(&manifest, &input, &media).unwrap_err();
    assert_eq!(errors[0].code, "media_type");

    let too_big = media_dir.join("huge.png");
    fs::write(&too_big, vec![0u8; 200]).unwrap();
    let mut media = BTreeMap::new();
    media.insert("shot".to_string(), too_big);
    let errors = resolve_template_values(&manifest, &input, &media).unwrap_err();
    assert_eq!(errors[0].code, "media_too_large");

    let ok = media_dir.join("My Photo.PNG");
    fs::write(&ok, vec![7u8; 32]).unwrap();
    let mut media = BTreeMap::new();
    media.insert("shot".to_string(), ok);
    let resolved = resolve_template_values(&manifest, &input, &media).unwrap();
    let path = resolved.values["shot"].as_str().unwrap();
    assert!(path.starts_with("assets/template/shot-my-photo-"));
    assert!(path.ends_with(".png"));
    assert_eq!(
        resolved.media[0].source.as_deref(),
        Some(media_dir.join("My Photo.PNG").as_path())
    );
}

#[test]
fn clone_template_copies_applies_and_preserves_source() {
    let resources = app_resources();
    let catalog = load_templates(&resources);
    let template = catalog.find("launch-promo").expect("launch-promo");
    let source_index =
        fs::read_to_string(catalog.root.join(&template.folder).join("index.html")).unwrap();
    let (root, store) = store("clone");

    let user_shot = root.join("my-shot.png");
    fs::write(&user_shot, vec![1u8; 4096]).unwrap();
    let mut values = BTreeMap::new();
    values.insert("product_name".into(), json!("Acme \"Rocket\""));
    values.insert("headline".into(), json!("Launch <fast> & safe"));
    values.insert("brand_color".into(), json!("#3366ff"));
    values.insert("feature_2".into(), json!("Ship without waiting"));
    let mut media = BTreeMap::new();
    media.insert("screenshot".to_string(), user_shot.clone());
    let result = store
        .create_from_template(
            template,
            TemplateCloneRequest {
                name: "Acme Launch".into(),
                values,
                media,
            },
        )
        .expect("clone");

    let dir = &result.summary.dir;
    assert!(dir.join(".framekit/project.json").is_file());
    assert!(dir.join(".framekit/template.json").is_file());
    assert!(dir.join("index.html").is_file());
    assert!(dir.join("design.md").is_file());
    assert!(dir.join("AGENTS.md").is_file());
    assert!(dir.join("assets/vendor/gsap.min.js").is_file());
    assert!(dir.join("assets/vendor/GSAP-LICENSE.txt").is_file());
    assert!(dir.join("assets/fonts/Outfit-Variable.ttf").is_file());
    assert!(!dir.join("template.json").exists());
    assert!(!dir.join("cover.png").exists());
    assert!(!dir.join("preview.mp4").exists());

    let meta = &result.summary.meta;
    assert_eq!(meta.name, "Acme Launch");
    assert_eq!(meta.aspect, Aspect::Landscape);
    assert_eq!(meta.fps, 30);
    assert_eq!(meta.duration, 20.0);
    let meta_template = meta.template.as_ref().expect("template ref");
    assert_eq!(meta_template.id, "launch-promo");
    assert_eq!(meta_template.version, "1.0.0");

    let record = load_template_record(dir).expect("record");
    assert_eq!(record.template_id, "launch-promo");
    assert_eq!(
        record.values_map().get("headline").and_then(Value::as_str),
        Some("Launch <fast> & safe")
    );
    assert_eq!(
        record
            .values_map()
            .get("brand_color")
            .and_then(Value::as_str),
        Some("#3366FF")
    );

    let html = fs::read_to_string(dir.join("index.html")).unwrap();
    assert!(html.contains("Launch &lt;fast&gt; &amp; safe"));
    assert!(html.contains("Acme &quot;Rocket&quot;"));
    assert!(!html.contains("Launch <fast>"));
    assert!(html.contains("\"default\":\"#3366FF\""));
    let copied_path = record.values_map()["screenshot"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(copied_path.starts_with("assets/template/screenshot-my-shot-"));
    let copied = dir.join(&copied_path);
    assert!(copied.is_file());
    assert_eq!(fs::metadata(&copied).unwrap().len(), 4096);
    assert!(html.contains(&format!("src=\"{copied_path}\"")));

    let agents = fs::read_to_string(dir.join("AGENTS.md")).unwrap();
    assert!(agents.contains("Launch Promo"));
    assert!(!agents.to_lowercase().contains("hyperframes"));
    assert!(!agents.contains("Phase "));
    assert!(agents.contains("**Headline** (`headline`, text): Launch <fast> & safe"));
    assert!(agents.contains("Preserve"));
    assert!(agents.contains(&result.prompt));

    // Built-in SVG default is copied without a source override and stays referenced.
    let second = store
        .create_from_template(
            template,
            TemplateCloneRequest {
                name: "Default Media".into(),
                values: BTreeMap::new(),
                media: BTreeMap::new(),
            },
        )
        .expect("second clone");
    assert!(
        second
            .summary
            .dir
            .join("assets/template/logo-default.svg")
            .is_file()
    );
    assert!(
        second
            .summary
            .dir
            .join("assets/template/screenshot-default.svg")
            .is_file()
    );
    let second_html = fs::read_to_string(second.summary.dir.join("index.html")).unwrap();
    assert!(second_html.contains("assets/template/screenshot-default.svg"));

    // Source template was never modified.
    let source_after =
        fs::read_to_string(catalog.root.join(&template.folder).join("index.html")).unwrap();
    assert_eq!(source_index, source_after);
    assert!(
        !catalog
            .root
            .join(&template.folder)
            .join(".framekit")
            .exists()
    );
}

#[test]
fn clone_validation_failure_creates_no_project() {
    let resources = app_resources();
    let template = find_template(&resources, "kinetic-title").unwrap();
    let (_root, store) = store("clone-invalid");
    let mut values = BTreeMap::new();
    values.insert("title".into(), json!(""));
    values.insert("brand_color".into(), json!("not-a-color"));
    let error = store
        .create_from_template(
            &template,
            TemplateCloneRequest {
                name: "Broken".into(),
                values,
                media: BTreeMap::new(),
            },
        )
        .unwrap_err();
    assert!(error.to_string().contains("required") || error.to_string().contains("color"));
    let entries = store.list().unwrap();
    assert!(
        entries.is_empty(),
        "no project should be created on validation errors"
    );
    assert!(
        !store
            .projects_dir()
            .read_dir()
            .unwrap()
            .any(|entry| entry.unwrap().path().is_dir())
    );
}

#[test]
fn cloned_template_feeds_agent_context_and_diff() {
    let resources = app_resources();
    let catalog = load_templates(&resources);
    let template = catalog.find("kinetic-title").expect("kinetic-title");
    let (_root, store) = store("context");
    let result = store
        .create_from_template(
            template,
            TemplateCloneRequest {
                name: "My Title".into(),
                values: BTreeMap::from([
                    ("title".to_string(), json!("FRAME IT")),
                    ("motion_variant".to_string(), json!("zoom")),
                ]),
                media: BTreeMap::new(),
            },
        )
        .expect("clone");
    let dir = &result.summary.dir;
    let resources_dir = app_resources();
    let payload = build_agent_context(dir, store.data_dir(), Some(&resources_dir), None, None)
        .expect("context");
    assert!(
        payload
            .block
            .contains("Template: Kinetic Title (kinetic-title v1.0.0)")
    );
    assert!(payload.block.contains("- Title (title): FRAME IT"));
    assert!(
        payload
            .block
            .contains("- Motion variant (motion_variant): zoom")
    );
    let snapshot = payload.snapshot;
    let template_ctx = snapshot.template.clone().expect("snapshot template");
    assert_eq!(template_ctx.id, "kinetic-title");
    assert_eq!(template_ctx.values.len(), 6);
    let rendered = render_context_block(&snapshot);
    assert_eq!(rendered, payload.block);

    // Changing a template value in the record changes the fingerprint and the change note.
    let mut record = load_template_record(dir).unwrap();
    for variable in &mut record.variables {
        if variable.id == "title" {
            variable.value = json!("NEW TITLE");
        }
    }
    write_template_record(dir, &record).unwrap();
    let next = build_agent_context(dir, store.data_dir(), Some(&resources_dir), None, None)
        .expect("context");
    assert_ne!(next.fingerprint, payload.fingerprint);
    let diff = diff_context(&snapshot, &next.snapshot);
    assert!(diff.changed);
    assert!(
        diff.lines
            .iter()
            .any(|line| line.contains("Template value Title (title): FRAME IT → NEW TITLE")),
        "diff lines: {:?}",
        diff.lines
    );
    assert!(next.block.contains("- Title (title): NEW TITLE"));
}

#[test]
fn template_catalog_reports_broken_entries_without_dropping_valid_ones() {
    let resources = temp_dir("catalog");
    let templates = resources.join("templates");
    fs::create_dir_all(templates.join("broken")).unwrap();
    fs::write(templates.join("broken/template.json"), "{not json").unwrap();
    copy_tree(
        &app_resources().join("templates/kinetic-title"),
        &templates.join("kinetic-title"),
    );
    let catalog = load_templates(&resources);
    assert_eq!(catalog.templates.len(), 1);
    assert_eq!(catalog.templates[0].id(), "kinetic-title");
    assert_eq!(catalog.failures.len(), 1);
    assert_eq!(catalog.failures[0].folder, "broken");
    assert!(catalog.failures[0].reason.contains("invalid template.json"));
}
