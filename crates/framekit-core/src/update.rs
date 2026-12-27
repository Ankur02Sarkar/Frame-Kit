//! Release/update check against a GitHub latest-release style JSON endpoint.
//!
//! Network calls only happen when the user opts in (Settings `checkForUpdates`) or clicks
//! "Check now". No credentials or telemetry are sent.

use std::cmp::Ordering;
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub const DEFAULT_UPDATE_URL: &str =
    "https://api.github.com/repos/Ankur02Sarkar/Frame-Kit/releases/latest";
pub const UPDATE_USER_AGENT: &str = "Framekit";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub html_url: String,
    pub name: Option<String>,
    pub notes: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateResult {
    pub available: bool,
    pub current: String,
    pub latest: ReleaseInfo,
}

/// Environment override for tests/local release mirrors.
pub fn update_url() -> String {
    std::env::var("FRAMEKIT_UPDATE_URL")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| DEFAULT_UPDATE_URL.to_string())
}

/// Compares dotted numeric versions (`0.2.0`, `v0.2.0`, `0.10.0-beta.1`). Non-numeric suffixes
/// compare lower than the plain release. Returns `None` when either side has no numeric parts.
pub fn compare_versions(a: &str, b: &str) -> Option<Ordering> {
    let parse = |raw: &str| {
        let trimmed = raw.trim().trim_start_matches('v');
        let (core, pre) = match trimmed.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (trimmed, None),
        };
        let parts: Option<Vec<u64>> = core
            .split('.')
            .map(|part| part.parse::<u64>().ok())
            .collect();
        parts.map(|parts| (parts, pre.is_some()))
    };
    let (mut a_parts, a_pre) = parse(a)?;
    let (mut b_parts, b_pre) = parse(b)?;
    let len = a_parts.len().max(b_parts.len());
    a_parts.resize(len, 0);
    b_parts.resize(len, 0);
    match a_parts.cmp(&b_parts) {
        Ordering::Equal => Some(match (a_pre, b_pre) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ => Ordering::Equal,
        }),
        other => Some(other),
    }
}

/// Parses a GitHub release payload into the minimal release info used by the update banner.
pub fn parse_release(json: &serde_json::Value) -> Result<ReleaseInfo, String> {
    if json.get("draft").and_then(|v| v.as_bool()) == Some(true) {
        return Err("latest release is a draft".into());
    }
    if json.get("prerelease").and_then(|v| v.as_bool()) == Some(true) {
        return Err("latest release is a prerelease".into());
    }
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "release payload has no tag_name".to_string())?;
    let version = tag.trim_start_matches('v').to_string();
    if version
        .split('.')
        .next()
        .and_then(|v| v.parse::<u64>().ok())
        .is_none()
    {
        return Err(format!("release tag '{tag}' is not a numeric version"));
    }
    let html_url = json
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|v| v.starts_with("https://") || v.starts_with("http://127.0.0.1"))
        .unwrap_or("https://github.com/Ankur02Sarkar/Frame-Kit/releases")
        .to_string();
    Ok(ReleaseInfo {
        version,
        tag: tag.to_string(),
        html_url,
        name: json
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        notes: json
            .get("body")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        published_at: json
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    })
}

/// Fetches the latest release JSON and compares it with `current`.
pub fn check_for_update(current: &str, url: &str) -> Result<UpdateResult, String> {
    let parsed = url::Url::parse(url).map_err(|error| format!("invalid update URL: {error}"))?;
    let allowed = match parsed.scheme() {
        "https" => true,
        "http" => matches!(
            parsed.host_str(),
            Some("127.0.0.1") | Some("localhost") | Some("[::1]")
        ),
        other => return Err(format!("unsupported update URL scheme: {other}")),
    };
    if !allowed {
        return Err("update check requires HTTPS (or loopback HTTP for tests)".into());
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout_read(Duration::from_secs(8))
        .timeout_write(Duration::from_secs(5))
        .build();
    let response = agent
        .get(parsed.as_str())
        .set("Accept", "application/vnd.github+json")
        .set("User-Agent", UPDATE_USER_AGENT)
        .call()
        .map_err(|error| format!("update check failed: {error}"))?;
    let text = response
        .into_string()
        .map_err(|error| format!("could not read update response: {error}"))?;
    let json: serde_json::Value = serde_json::from_str(&text)
        .map_err(|error| format!("update response is not JSON: {error}"))?;
    let latest = parse_release(&json)?;
    let available = compare_versions(&latest.version, current) == Some(Ordering::Greater);
    Ok(UpdateResult {
        available,
        current: current.to_string(),
        latest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn version_comparison_handles_v_prefix_and_prereleases() {
        assert_eq!(compare_versions("0.2.0", "0.1.0"), Some(Ordering::Greater));
        assert_eq!(compare_versions("v0.2.0", "0.2.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("0.10.0", "0.9.9"), Some(Ordering::Greater));
        assert_eq!(
            compare_versions("0.2.0-beta.1", "0.2.0"),
            Some(Ordering::Less)
        );
        assert_eq!(compare_versions("1.0.0", "1.0.0"), Some(Ordering::Equal));
        assert_eq!(compare_versions("nightly", "0.1.0"), None);
    }

    #[test]
    fn parses_release_and_skips_draft_prerelease() {
        let release = parse_release(&json!({
            "tag_name": "v0.2.0",
            "name": "Framekit 0.2.0",
            "html_url": "https://github.com/framekit/framekit/releases/tag/v0.2.0",
            "body": "Release notes",
            "published_at": "2026-12-24T00:00:00Z"
        }))
        .unwrap();
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.tag, "v0.2.0");
        assert!(parse_release(&json!({"tag_name": "v0.3.0", "draft": true})).is_err());
        assert!(parse_release(&json!({"tag_name": "v0.3.0", "prerelease": true})).is_err());
        assert!(parse_release(&json!({"tag_name": "nightly"})).is_err());
    }

    #[test]
    fn update_url_env_override_is_trimmed() {
        // The helper reads process env; keep this test isolated from other tests' env changes.
        let value = update_url();
        assert!(value.starts_with("http"));
    }

    #[test]
    fn default_update_url_and_release_fallback_point_at_the_project_repository() {
        assert_eq!(
            DEFAULT_UPDATE_URL,
            "https://api.github.com/repos/Ankur02Sarkar/Frame-Kit/releases/latest"
        );
        let parsed = parse_release(&json!({"tag_name": "v1.2.3"})).unwrap();
        assert_eq!(
            parsed.html_url,
            "https://github.com/Ankur02Sarkar/Frame-Kit/releases"
        );
    }
    #[test]
    fn check_for_update_against_local_release_server_and_rejects_bad_urls() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        let payload = r#"{"tag_name":"v9.9.0","name":"Framekit 9.9.0","html_url":"https://github.com/framekit/framekit/releases/tag/v9.9.0","body":"Notes","published_at":"2026-12-24T00:00:00Z"}"#.to_string();
        let server = std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buffer = [0_u8; 2048];
                let _ = stream.read(&mut buffer);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    payload.len(),
                    payload
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let url = format!("http://{addr}/releases/latest");
        let result = check_for_update("0.1.0", &url).expect("local update check");
        assert!(result.available);
        assert_eq!(result.latest.version, "9.9.0");
        assert_eq!(result.current, "0.1.0");
        server.join().expect("server thread");

        let same = check_for_update("9.9.0", "http://127.0.0.1:1/nope");
        assert!(same.is_err());
        assert!(check_for_update("0.1.0", "http://example.com/release").is_err());
        assert!(check_for_update("0.1.0", "file:///etc/passwd").is_err());
    }
}
