use cargo_packager_updater::{Config, Error, Update, UpdaterBuilder, WindowsConfig, check_update};
use modula_java::{HostArch, HostOs, HostTarget};

// TODO(release): replace UPDATER_PUBKEY with your own Minisign public key (`cargo packager signer generate`)
// or set MODULA_UPDATER_PUBKEY / MODULA_GITHUB_REPO at build time.
pub const UPDATER_PUBKEY: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDFGODk3MkMyMjg0MjFDMDUKUldRRkhFSW93bktKSHpkWjNEMXNzaDVINVpCTU8xSnhuK2RnV0dTZ2FkcFJWbG1zUkhGYTNjaUkK";
pub fn updater_endpoint() -> String {
    format!(
        "https://github.com/{}/releases/latest/download/latest.json",
        modula_common::constants::GITHUB_REPO
    )
}

pub fn releases_url() -> String {
    format!(
        "https://github.com/{}/releases/latest",
        modula_common::constants::GITHUB_REPO
    )
}

pub fn updater_pubkey() -> &'static str {
    option_env!("MODULA_UPDATER_PUBKEY").unwrap_or(UPDATER_PUBKEY)
}

/// Whether this install may replace itself with a downloaded update.
/// Debug builds and Linux `.deb` installs (not running from an AppImage) only get the
/// manual-download notification.
pub fn can_self_update() -> bool {
    if cfg!(debug_assertions) || autoupdate_disabled() {
        return false;
    }

    // cargo-packager-updater can only replace an AppImage in place; deb/rpm installs live
    // under a package-managed path that an install would fail on or clobber
    #[cfg(target_os = "linux")]
    if std::env::var_os("APPIMAGE").is_none() {
        return false;
    }

    true
}

/// Opt-out for machines or forks: `MODULA_DISABLE_AUTOUPDATE=1` turns update checks off.
fn autoupdate_disabled() -> bool {
    std::env::var_os("MODULA_DISABLE_AUTOUPDATE")
        .is_some_and(|val| val.eq_ignore_ascii_case("1"))
}

pub fn check_for_update() -> anyhow::Result<Option<Update>> {
    if autoupdate_disabled() {
        return Ok(None);
    }

    let current: cargo_packager_updater::semver::Version = env!("CARGO_PKG_VERSION").parse()?;
    let config = Config {
        endpoints: vec![updater_endpoint().parse()?],
        pubkey: updater_pubkey().into(),
        // The NSIS installer recreates the desktop and start menu shortcuts on every passive
        // install unless told not to, which brings back a shortcut the user deleted
        windows: Some(WindowsConfig {
            installer_args: Some(vec!["/NS".into()]),
            ..Default::default()
        }),
    };

    if let Some(target) = native_update_target(HostTarget::CURRENT, HostTarget::native().arch) {
        let native = UpdaterBuilder::new(current.clone(), config.clone())
            .target(target)
            .build()?
            .check();
        match native {
            Err(Error::TargetNotFound(_)) => {
                tracing::info!(
                    target,
                    "release has no native build, keeping this architecture"
                );
            }
            result => return Ok(result?),
        }
    }

    Ok(check_update(current, config)?)
}

fn native_update_target(built_for: HostTarget, native: HostArch) -> Option<&'static str> {
    match (built_for.os, built_for.arch, native) {
        (HostOs::Windows, HostArch::X86_64, HostArch::Aarch64) => Some("windows-aarch64"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_emulated_windows_x64_build_moves_to_arm64() {
        let target = |os, arch, native| native_update_target(HostTarget { arch, os }, native);
        let (x64, arm64) = (HostArch::X86_64, HostArch::Aarch64);

        assert_eq!(target(HostOs::Windows, x64, arm64), Some("windows-aarch64"));
        assert_eq!(target(HostOs::Windows, x64, x64), None);
        assert_eq!(target(HostOs::Windows, arm64, arm64), None);
        assert_eq!(target(HostOs::MacOs, x64, arm64), None);
    }
}
