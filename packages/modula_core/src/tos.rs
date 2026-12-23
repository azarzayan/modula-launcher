use serde::{Deserialize, Serialize};

use crate::LauncherResult;
use modula_common::constants;
use modula_net::RequestClient;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TermsDocument {
    pub version: u32,
    #[serde(default)]
    pub privacy_version: Option<u32>,
    #[serde(default)]
    pub updated_at: Option<String>,
    pub terms: String,
    #[serde(default)]
    pub privacy: Option<String>,
    #[serde(default)]
    pub terms_url: Option<String>,
    #[serde(default)]
    pub privacy_url: Option<String>,
}

impl TermsDocument {
    pub fn terms_url(&self) -> &str {
        self.terms_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or(constants::TOS_URL)
    }

    pub fn privacy_url(&self) -> &str {
        self.privacy_url
            .as_deref()
            .filter(|url| !url.trim().is_empty())
            .unwrap_or(constants::PRIVACY_URL)
    }

    pub fn privacy_version(&self) -> u32 {
        self.privacy_version.unwrap_or(self.version)
    }

    pub fn privacy_body(&self) -> Option<&str> {
        self.privacy
            .as_deref()
            .filter(|body| !body.trim().is_empty())
    }
}

const MODULA_TERMS_MD: &str = "## Modula Launcher Terms & Open Source License\n\n\
Modula Launcher is free, open-source software licensed under the **GNU General Public License v3.0 (GPL-3.0-only)**.\n\n\
### Key Commitments\n\
- **Local Ownership:** Your Minecraft instances, worlds, saves, configs, and SmartTune snapshots remain on your computer inside your selected Modula directory.\n\
- **No Lock-In:** Modula runs standard Vanilla, Fabric, Forge, NeoForge, and Quilt profiles and creates automatic backups before editing `options.txt`.\n\
- **Minecraft EULA:** Using Minecraft requires a legitimate account and compliance with Mojang's Minecraft End User License Agreement (EULA).";

const MODULA_PRIVACY_MD: &str = "## Modula Launcher Privacy Policy\n\n\
Modula Launcher is designed to stay local-first with zero background telemetry or advertising trackers.\n\n\
### What Stays on Your Device\n\
- Launcher settings, SQLite cluster database (`user_data.db`), SmartTune hardware profiles, and account tokens stay inside your local Modula data directory.\n\n\
### Direct Network Connections\n\
- **Microsoft / Mojang:** Used exclusively when you sign in, refresh tokens, or download official Minecraft assets.\n\
- **Modrinth & CurseForge:** Used directly when you search, download, or update mods, resource packs, and shaders.\n\
- **Java & Loader Metadata:** Used when fetching Adoptium/Azul/Mojang JDK runtimes and mod loader manifests.\n\n\
We never sell data, track your gameplay sessions, or send background analytics without explicit consent.";

#[tracing::instrument(level = "debug", skip(_net))]
pub async fn fetch_terms(_net: &RequestClient) -> LauncherResult<TermsDocument> {
    Ok(TermsDocument {
        version: 1,
        privacy_version: Some(1),
        updated_at: None,
        terms: MODULA_TERMS_MD.to_string(),
        privacy: Some(MODULA_PRIVACY_MD.to_string()),
        terms_url: None,
        privacy_url: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_document() {
        let raw = br###"{"version":2,"terms":"## Terms\n\nBe nice."}"###;
        let document: TermsDocument = serde_json::from_slice(raw).unwrap();

        assert_eq!(document.version, 2);
        assert_eq!(document.terms, "## Terms\n\nBe nice.");
        assert_eq!(document.terms_url(), constants::TOS_URL);
        assert_eq!(document.privacy_url(), constants::PRIVACY_URL);
    }

    #[test]
    fn privacy_version_falls_back_to_terms_version() {
        let raw = br#"{"version":4,"terms":"x"}"#;
        let document: TermsDocument = serde_json::from_slice(raw).unwrap();

        assert_eq!(document.privacy_version(), 4);
        assert_eq!(document.privacy_body(), None);
    }

    #[test]
    fn privacy_version_is_independent_when_published() {
        let raw = br###"{"version":4,"privacy_version":2,"terms":"x","privacy":"## Privacy"}"###;
        let document: TermsDocument = serde_json::from_slice(raw).unwrap();

        assert_eq!(document.version, 4);
        assert_eq!(document.privacy_version(), 2);
        assert_eq!(document.privacy_body(), Some("## Privacy"));
    }

    #[test]
    fn blank_privacy_body_is_treated_as_absent() {
        let raw = br#"{"version":1,"terms":"x","privacy":"   "}"#;
        let document: TermsDocument = serde_json::from_slice(raw).unwrap();

        assert_eq!(document.privacy_body(), None);
    }

    #[test]
    fn document_urls_override_constants() {
        let raw = br#"{"version":1,"terms":"x","terms_url":"https://example.com/tos","privacy_url":"  "}"#;
        let document: TermsDocument = serde_json::from_slice(raw).unwrap();

        assert_eq!(document.terms_url(), "https://example.com/tos");
        assert_eq!(document.privacy_url(), constants::PRIVACY_URL);
    }
}
