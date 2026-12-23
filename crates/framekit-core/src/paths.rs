//! Platform data-directory resolution.
//!
//! `FRAMEKIT_HOME` overrides the data directory for tests and development; otherwise the app
//! follows the platform convention: macOS Application Support, Windows APPDATA, or XDG data.

use std::env;
use std::path::{Path, PathBuf};

use crate::error::{CoreError, CoreResult};

/// Resolved Framekit data locations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    data_dir: PathBuf,
}

impl Paths {
    /// Resolves the data directory from the current process environment.
    pub fn resolve() -> CoreResult<Self> {
        let env = |key: &str| env::var(key).ok();
        Self::resolve_with(&env)
    }

    /// Resolves the data directory from an injected environment lookup (for tests).
    pub fn resolve_with(env: &dyn Fn(&str) -> Option<String>) -> CoreResult<Self> {
        if let Some(home) = env("FRAMEKIT_HOME")
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
        {
            let expanded = expand_tilde(&home, env)?;
            let absolute = if expanded.is_absolute() {
                expanded
            } else {
                env::current_dir()
                    .map_err(|error| CoreError::io(".", error))?
                    .join(expanded)
            };
            return Ok(Self { data_dir: absolute });
        }

        let home = env("HOME")
            .or_else(|| env("USERPROFILE"))
            .filter(|value| !value.trim().is_empty());

        #[cfg(target_os = "macos")]
        {
            let home = home.ok_or(CoreError::NoDataDir)?;
            Ok(Self {
                data_dir: PathBuf::from(home)
                    .join("Library")
                    .join("Application Support")
                    .join("Framekit"),
            })
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = env("APPDATA").filter(|value| !value.trim().is_empty()) {
                return Ok(Self {
                    data_dir: PathBuf::from(appdata).join("Framekit"),
                });
            }
            let home = home.ok_or(CoreError::NoDataDir)?;
            Ok(Self {
                data_dir: PathBuf::from(home).join("AppData/Roaming/Framekit"),
            })
        }

        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            if let Some(xdg) = env("XDG_DATA_HOME").filter(|value| !value.trim().is_empty()) {
                return Ok(Self {
                    data_dir: PathBuf::from(xdg).join("framekit"),
                });
            }
            let home = home.ok_or(CoreError::NoDataDir)?;
            Ok(Self {
                data_dir: PathBuf::from(home).join(".local/share/framekit"),
            })
        }
    }

    /// Uses an explicit data directory (tests, portable setups).
    pub fn at(data_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
        }
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn settings_path(&self) -> PathBuf {
        self.data_dir.join("settings.json")
    }

    pub fn default_projects_dir(&self) -> PathBuf {
        self.data_dir.join("projects")
    }

    pub fn trash_dir(&self) -> PathBuf {
        self.data_dir.join("trash")
    }

    pub fn runtime_dir(&self) -> PathBuf {
        self.data_dir.join("runtime")
    }

    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir.join("logs")
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.data_dir.join("skills")
    }

    /// Creates the standard app-data folders if needed.
    pub fn ensure_layout(&self) -> CoreResult<()> {
        for path in [
            self.data_dir.clone(),
            self.default_projects_dir(),
            self.runtime_dir(),
            self.logs_dir(),
            self.skills_dir(),
        ] {
            create_dir(&path)?;
        }
        Ok(())
    }
}

fn create_dir(path: &Path) -> CoreResult<()> {
    std::fs::create_dir_all(path).map_err(|error| CoreError::io(path, error))
}

fn expand_tilde(value: &str, env: &dyn Fn(&str) -> Option<String>) -> CoreResult<PathBuf> {
    if value == "~" || value.starts_with("~/") || value.starts_with("~\\") {
        let home = env("HOME")
            .or_else(|| env("USERPROFILE"))
            .ok_or(CoreError::NoDataDir)?;
        let rest = value
            .strip_prefix('~')
            .unwrap_or("")
            .trim_start_matches(['/', '\\']);
        return Ok(if rest.is_empty() {
            PathBuf::from(home)
        } else {
            PathBuf::from(home).join(rest)
        });
    }
    Ok(PathBuf::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env_map(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        move |key: &str| map.get(key).cloned()
    }

    #[test]
    fn frame_kit_home_overrides_platform_defaults() {
        let env = env_map(&[
            ("FRAMEKIT_HOME", "/tmp/framekit-test-home"),
            ("HOME", "/home/me"),
        ]);
        let paths = Paths::resolve_with(&env).expect("resolved");
        assert_eq!(paths.data_dir(), Path::new("/tmp/framekit-test-home"));
        assert_eq!(
            paths.default_projects_dir(),
            Path::new("/tmp/framekit-test-home/projects")
        );
    }

    #[test]
    fn tilde_in_frame_kit_home_expands_to_home() {
        let env = env_map(&[("FRAMEKIT_HOME", "~/fk-home"), ("HOME", "/home/me")]);
        let paths = Paths::resolve_with(&env).expect("resolved");
        assert_eq!(paths.data_dir(), Path::new("/home/me/fk-home"));
    }

    #[test]
    fn missing_environment_reports_no_data_dir() {
        let env = env_map(&[]);
        let error = Paths::resolve_with(&env).expect_err("must fail");
        assert!(matches!(error, CoreError::NoDataDir));
    }
}
