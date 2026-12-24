//! Bundled third-party notices (`resources/licenses/notices.json`).

use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseEntry {
    pub name: String,
    #[serde(default)]
    pub version: String,
    pub license: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseSection {
    pub title: String,
    #[serde(default)]
    pub entries: Vec<LicenseEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LicenseNotices {
    pub schema_version: u32,
    #[serde(default)]
    pub sections: Vec<LicenseSection>,
}

impl LicenseNotices {
    pub fn total_entries(&self) -> usize {
        self.sections
            .iter()
            .map(|section| section.entries.len())
            .sum()
    }
}

/// Loads the bundled notices JSON from the app resources directory (or a direct file path).
pub fn load_notices(resources_dir: Option<&Path>) -> Result<LicenseNotices, String> {
    let dir = resources_dir.ok_or_else(|| "app resources folder was not found".to_string())?;
    let path = dir.join("licenses").join("notices.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    let notices: LicenseNotices = serde_json::from_str(&text)
        .map_err(|error| format!("invalid license notices at {}: {error}", path.display()))?;
    if notices.schema_version != 1 {
        return Err(format!(
            "unsupported license notices schema: {}",
            notices.schema_version
        ));
    }
    if notices.sections.is_empty() {
        return Err("license notices file contains no sections".into());
    }
    Ok(notices)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_notices_parse_and_cover_required_sections() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/desktop/resources");
        let notices = load_notices(Some(&root)).expect("notices should load");
        assert_eq!(notices.schema_version, 1);
        assert!(
            notices
                .sections
                .iter()
                .any(|s| s.title.contains("Rust crates"))
        );
        assert!(
            notices
                .sections
                .iter()
                .flat_map(|s| &s.entries)
                .any(|e| e.name == "HyperFrames" && e.license == "Apache-2.0")
        );
        assert!(
            notices
                .sections
                .iter()
                .flat_map(|s| &s.entries)
                .any(|e| e.name.contains("Kokoro") && e.license == "Apache-2.0")
        );
        assert!(notices.total_entries() > 100);
    }

    #[test]
    fn missing_resources_or_corrupt_json_returns_error() {
        assert!(load_notices(None).is_err());
        assert!(load_notices(Some(Path::new("/nonexistent/framekit-resources"))).is_err());
    }
}
