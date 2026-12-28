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

    /// App-private library root (dot-prefixed under the data directory).
    pub fn private_library_dir(&self) -> PathBuf {
        self.data_dir.join(".library")
    }

    /// Opaque-folder project store root.
    pub fn private_projects_dir(&self) -> PathBuf {
        self.private_library_dir().join("projects")
    }

    /// Backwards-compatible name for the active project store root.
    pub fn default_projects_dir(&self) -> PathBuf {
        self.private_projects_dir()
    }

    /// Pre-private-library default location, kept only for one-time migration discovery.
    pub fn legacy_default_projects_dir(&self) -> PathBuf {
        self.data_dir.join("projects")
    }

    /// App-private project trash root.
    pub fn trash_dir(&self) -> PathBuf {
        self.private_library_dir().join("trash")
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
            self.private_library_dir(),
            self.private_projects_dir(),
            self.runtime_dir(),
            self.logs_dir(),
            self.skills_dir(),
        ] {
            create_dir(&path)?;
        }
        set_private_dir_permissions(&self.private_library_dir());
        set_private_dir_permissions(&self.private_projects_dir());
        Ok(())
    }
}

fn create_dir(path: &Path) -> CoreResult<()> {
    std::fs::create_dir_all(path).map_err(|error| CoreError::io(path, error))
}

/// Best-effort owner-only directory permissions for private project storage.
pub fn set_private_dir_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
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
            Path::new("/tmp/framekit-test-home/.library/projects")
        );
        assert_eq!(
            paths.legacy_default_projects_dir(),
            Path::new("/tmp/framekit-test-home/projects")
        );
        assert_eq!(
            paths.trash_dir(),
            Path::new("/tmp/framekit-test-home/.library/trash")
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

/// Candidate app-resource directories for a packaged executable, in priority order.
///
/// `rune bundle` copies `apps/desktop/resources` under `<bundle resources>/resources`, so the
/// app's resource root is the inner directory. Existing installs that placed resources
/// directly in `Contents/Resources` remain supported.
pub fn app_resources_candidates(exe: &Path) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    let Some(exe_dir) = exe.parent() else {
        return candidates;
    };
    // macOS `.app/Contents/MacOS/<bin>` -> `.app/Contents/Resources/resources`.
    if let Some(contents) = exe_dir.parent()
        && contents.file_name().and_then(|name| name.to_str()) == Some("Contents")
    {
        let resources = contents.join("Resources");
        candidates.push(resources.join("resources"));
        candidates.push(resources);
    }
    // Windows portable/zip layout: `<install>/<bin>.exe` + `<install>/resources`.
    candidates.push(exe_dir.join("resources"));
    // Linux FHS / AppImage: `/usr/bin/<bin>` + `/usr/share/framekit-desktop/resources`.
    if let Some(prefix) = exe_dir.parent() {
        candidates.push(
            prefix
                .join("share")
                .join("framekit-desktop")
                .join("resources"),
        );
        candidates.push(prefix.join("share").join("framekit").join("resources"));
        candidates.push(
            prefix
                .join("lib")
                .join("framekit-desktop")
                .join("resources"),
        );
    }
    // mac-style Contents/Resources layout when symlinked or launched through wrappers.
    candidates.push(exe_dir.join("../Resources/resources"));
    candidates.push(exe_dir.join("Resources/resources"));
    candidates
}

/// Resolves the first existing packaged resources directory for `exe`.
pub fn app_resources_dir_for(exe: &Path) -> Option<PathBuf> {
    app_resources_candidates(exe)
        .into_iter()
        .find(|candidate| candidate.is_dir())
}

/// Candidate Node executables bundled under `<app_resources>/runtime/node`.
pub fn bundled_node_candidates(resources: &Path) -> Vec<PathBuf> {
    let dir = resources.join("runtime").join("node");
    let candidates = vec![
        dir.join("node").join("bin").join("node"),
        dir.join("node.exe"),
        dir.join("bin").join("node"),
        dir.join("node"),
        dir.join("bin").join("node.exe"),
    ];
    candidates
}

/// True when the path looks like a packaged runtime entry under `<resources>/runtime`.
pub fn packaged_runtime_entry(resources: &Path, entry: &str) -> PathBuf {
    resources.join("runtime").join("dist").join(entry)
}

#[cfg(test)]
mod package_tests {
    use super::*;

    #[test]
    fn packaged_resource_candidates_cover_macos_windows_and_linux() {
        let exe = Path::new("/Applications/Framekit.app/Contents/MacOS/framekit-desktop");
        let candidates = app_resources_candidates(exe);
        assert_eq!(
            candidates[0],
            PathBuf::from("/Applications/Framekit.app/Contents/Resources/resources")
        );
        assert!(candidates.contains(&PathBuf::from(
            "/Applications/Framekit.app/Contents/Resources"
        )));
        let win =
            app_resources_candidates(Path::new("C:/Program Files/Framekit/framekit-desktop.exe"));
        assert!(win.iter().any(|path| path.ends_with("resources")));
        let linux = app_resources_candidates(Path::new("/usr/bin/framekit-desktop"));
        assert!(linux.contains(&PathBuf::from("/usr/share/framekit-desktop/resources")));
    }

    #[test]
    fn bundled_node_candidates_include_platform_layouts() {
        let resources = Path::new("/app/resources");
        let candidates = bundled_node_candidates(resources);
        assert!(candidates.contains(&resources.join("runtime/node/bin/node")));
        assert!(candidates.contains(&resources.join("runtime/node/node.exe")));
        assert_eq!(
            packaged_runtime_entry(resources, "media-host.js"),
            resources.join("runtime/dist/media-host.js")
        );
    }
}
