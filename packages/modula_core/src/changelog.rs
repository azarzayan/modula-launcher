use std::time::Duration;

use serde::Deserialize;

use crate::LauncherResult;
use modula_common::constants::GITHUB_REPO;
use modula_net::RequestClient;

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct ChangelogEntry {
    pub version: String,
    pub body: String,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
}

fn fallback_changelog() -> Vec<ChangelogEntry> {
    vec![ChangelogEntry {
        version: env!("CARGO_PKG_VERSION").to_string(),
        body: "\
### Modula Launcher 2.0
- Redesigned workspace UI with live **God Rays** and **Starfield** backdrops, **Liquid Glass** reveal splash, compact **SmartTune** hardware presets (`Potato`, `PvP`, `SMP`, `Quality`), and custom version artwork.
- Added native built-in **Malayalam (`മലയാളം` / `ml_IN`)** UI translation with synced **Noto Sans Malayalam UI** typography alongside `Poppins`.
- Added standalone **Offline Account** support alongside Microsoft sign-in across Onboarding, Settings, and Launch preflight.
- Unified **Crash & Telemetry Diagnostics** with one-click **Fix with SmartTune** remediation and Quick Action (`Ctrl+K`) navigation.
- Added **Modula Obsidian** (dark) and **Modula Daylight** (light) themes across the workspace."
            .to_string(),
    }]
}

fn parse_github_releases(bytes: &[u8]) -> Option<Vec<ChangelogEntry>> {
    let releases: Vec<GithubRelease> = serde_json::from_slice(bytes).ok()?;
    let entries: Vec<ChangelogEntry> = releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let version = release.tag_name.trim().trim_start_matches('v').to_string();
            if version.is_empty() {
                return None;
            }
            let body = release
                .body
                .as_deref()
                .map(str::trim)
                .filter(|b| !b.is_empty())
                .map(ToString::to_string)
                .or_else(|| {
                    release
                        .name
                        .as_deref()
                        .map(str::trim)
                        .filter(|n| !n.is_empty())
                        .map(|n| format!("### {n}"))
                })
                .unwrap_or_else(|| format!("### Modula {version}"));
            Some(ChangelogEntry { version, body })
        })
        .collect();

    (!entries.is_empty()).then_some(entries)
}

#[tracing::instrument(level = "debug", skip(net))]
pub async fn fetch_changelog(net: &RequestClient) -> LauncherResult<Vec<ChangelogEntry>> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=10");
    let response = net
        .http()
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(6))
        .send()
        .await;

    match response {
        Ok(resp) if resp.status().is_success() => {
            if let Ok(bytes) = resp.bytes().await
                && let Some(entries) = parse_github_releases(&bytes)
            {
                return Ok(entries);
            }
        }
        Ok(resp) => {
            tracing::debug!(status = %resp.status(), "github releases changelog returned non-success; using built-in notes");
        }
        Err(err) => {
            tracing::debug!("github releases changelog unreachable ({err}); using built-in notes");
        }
    }

    Ok(fallback_changelog())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_releases_and_skips_drafts() {
        let payload = br#"[
            {"tag_name":"v2.1.0","name":"Modula 2.1","body":"- New features","draft":false},
            {"tag_name":"v2.2.0-rc","name":"Draft","body":"WIP","draft":true},
            {"tag_name":"2.0.0","name":"Release 2.0","body":"","draft":false}
        ]"#;

        let entries = parse_github_releases(payload).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].version, "2.1.0");
        assert_eq!(entries[0].body, "- New features");
        assert_eq!(entries[1].version, "2.0.0");
        assert_eq!(entries[1].body, "### Release 2.0");
    }

    #[test]
    fn empty_github_release_list_returns_none_so_fallback_applies() {
        assert!(parse_github_releases(b"[]").is_none());
        assert!(!fallback_changelog().is_empty());
    }
}
