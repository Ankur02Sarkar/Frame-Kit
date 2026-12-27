//! OS desktop integration helpers shared by views: file-manager reveal with a platform fallback.

use std::path::Path;
use std::process::Command;

use rune::Tx;

/// Reveals `path` in Finder / Explorer / the session file manager.
///
/// Prefers Rune's native `Tx::reveal_path`; if that backend reports an error we fall back to
/// launching the platform file-manager command directly, always with argv arguments (never a
/// shell string). Errors from both paths are combined for the caller's toast.
pub fn reveal_in_file_manager(tx: &mut Tx, path: &Path) -> Result<(), String> {
    match tx.reveal_path(path) {
        Ok(()) => Ok(()),
        Err(native_error) => platform_reveal(path)
            .map_err(|fallback_error| format!("{native_error}; {fallback_error}")),
    }
}

fn platform_reveal(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("could not open Finder: {error}"))
    }
    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("could not open Explorer: {error}"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = path.parent().unwrap_or(path);
        Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("could not open the file manager: {error}"))
    }
    #[cfg(not(any(unix, target_os = "windows")))]
    {
        let _ = path;
        Err("revealing files is not supported on this platform".into())
    }
}

/// Replaces internal engine brand names in user-visible error/diagnostic text.
///
/// Raw sidecar error strings may mention the underlying engine; product copy shows Framekit
/// instead. Legal attribution (licenses/notices) never goes through this helper.
pub fn user_facing_error(message: &str) -> String {
    message
        .replace("HyperFrames", "Framekit")
        .replace("HYPERFRAMES", "FRAMEKIT")
        .replace("hyperframes", "framekit")
        .replace("hyperframe", "framekit")
}
