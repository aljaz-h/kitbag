//! In-app updating.
//!
//! The rules, in one place:
//! * Nothing is installed unless a minisign signature made with the key built into this program
//!   verifies the exact file, release version and asset name (see `verify`). No fallback.
//! * Files come only from `https://github.com/aljaz-h/kitbag/releases/download/v<version>/`.
//!   The address is built from the version, never taken from the feed.
//! * The policy switch that turns off update checks also turns off installing.
//! * Portable copies are replaced file by file with a backup and a journal (`apply`); installed
//!   copies (MSI) are updated by running the verified installer (`msi`).

pub mod apply;
pub mod download;
pub mod extract;
pub mod flow;
pub mod msi;
pub mod verify;

use crate::{platform, policy};

pub const RELEASES: &str = "https://github.com/aljaz-h/kitbag/releases/download";

pub fn zip_asset(version: &str) -> String {
    format!("kitbag-{version}-windows-x64.zip")
}
pub fn msi_asset(version: &str) -> String {
    format!("kitbag-{version}-x64.msi")
}
pub fn sig_asset(asset: &str) -> String {
    format!("{asset}.minisig")
}

/// Where a release file is downloaded from.
pub fn asset_url(version: &str, asset: &str) -> String {
    #[cfg(feature = "update-test")]
    if let Ok(base) = std::env::var("KITBAG_UPDATE_TEST_BASE") {
        return format!("{}/{asset}", base.trim_end_matches('/'));
    }
    format!("{RELEASES}/v{version}/{asset}")
}

/// Is this address one we are willing to download from?
pub fn url_allowed(u: &str) -> bool {
    #[cfg(feature = "update-test")]
    if let Ok(base) = std::env::var("KITBAG_UPDATE_TEST_BASE") {
        return u.starts_with(base.trim_end_matches('/'));
    }
    u.starts_with(&format!("{RELEASES}/v")) && !u.contains(char::is_whitespace) && !u.contains("..")
}

/// Organisation policy: when update checks are off, installing is off too.
pub fn allowed() -> Result<(), String> {
    allowed_with(policy::current())
}

pub fn allowed_with(p: &policy::Policy) -> Result<(), String> {
    if p.updates_disabled() {
        return Err("Blocked: updates are turned off by your organisation.".into());
    }
    if p.network_lookups_disabled() {
        return Err("Blocked: internet access for lookups is turned off by your organisation.".into());
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// A folder (USB stick, share, unzipped): files are replaced in place.
    Portable,
    /// Installed by the MSI: the verified installer is run instead.
    Msi,
}

pub fn install_kind() -> InstallKind {
    if platform::installed() {
        InstallKind::Msi
    } else {
        InstallKind::Portable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_built_from_the_version() {
        assert_eq!(asset_url("0.6.0", &zip_asset("0.6.0")), "https://github.com/aljaz-h/kitbag/releases/download/v0.6.0/kitbag-0.6.0-windows-x64.zip");
        assert_eq!(sig_asset(&msi_asset("0.6.0")), "kitbag-0.6.0-x64.msi.minisig");
    }

    #[cfg(not(feature = "update-test"))]
    #[test]
    fn only_this_repository_is_allowed() {
        assert!(url_allowed("https://github.com/aljaz-h/kitbag/releases/download/v0.6.0/x.zip"));
        assert!(!url_allowed("http://github.com/aljaz-h/kitbag/releases/download/v0.6.0/x.zip"));
        assert!(!url_allowed("https://github.com/someone-else/kitbag/releases/download/v0.6.0/x.zip"));
        assert!(!url_allowed("https://github.com.evil.example/aljaz-h/kitbag/releases/download/v1/x.zip"));
        assert!(!url_allowed("https://github.com/aljaz-h/kitbag/releases/download/v0.6.0/../../x.zip"));
    }

    #[test]
    fn policy_that_disables_checks_disables_installing() {
        let layer = |k: &str| -> policy::Layer { ("test".to_string(), [(k.to_string(), policy::PolicyValue::Flag(true))].into_iter().collect()) };
        assert!(allowed_with(&policy::Policy::default()).is_ok());
        assert!(allowed_with(&policy::Policy::resolve(&[layer(policy::DISABLE_UPDATE_CHECK)])).is_err());
        assert!(allowed_with(&policy::Policy::resolve(&[layer(policy::DISABLE_NETWORK_LOOKUPS)])).is_err());
    }
}
