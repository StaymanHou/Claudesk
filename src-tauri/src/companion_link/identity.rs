//! Prod vs dev for the companion link, from the running bundle identifier.
//!
//! THE one rule is `hook_install::commands::is_dev_identity` (only a trailing `.dev` is dev), the
//! single source every other per-identity name already follows. ⚠️ Never `cfg(debug_assertions)`:
//! a `tauri build --debug` of the PROD identity must exercise the Keychain path (arch §C).

use crate::hook_install::commands::is_dev_identity;

/// The default port per identity (arch §B), so a dev build and the installed app can both run
/// with the link on. Stored in `link.json` on first enable; it travels in the pairing QR.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const DEFAULT_PORT_PROD: u16 = 47823;
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const DEFAULT_PORT_DEV: u16 = 47824;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum LinkIdentity {
    Prod,
    Dev,
}

impl LinkIdentity {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn from_identifier(identifier: &str) -> Self {
        if is_dev_identity(identifier) {
            LinkIdentity::Dev
        } else {
            LinkIdentity::Prod
        }
    }

    pub fn default_port(self) -> u16 {
        match self {
            LinkIdentity::Prod => DEFAULT_PORT_PROD,
            LinkIdentity::Dev => DEFAULT_PORT_DEV,
        }
    }

    /// The `hello.identity` wire string (protocol delta 4): the phone shows it, so a dev build
    /// paired for testing is never mistaken for the real one.
    pub fn wire(self) -> &'static str {
        match self {
            LinkIdentity::Prod => "prod",
            LinkIdentity::Dev => "dev",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_follows_the_one_dev_rule_and_picks_its_port() {
        let dev = LinkIdentity::from_identifier("com.claudesk.app.dev");
        assert_eq!(dev, LinkIdentity::Dev);
        assert_eq!(dev.default_port(), 47824);
        assert_eq!(dev.wire(), "dev");

        for prod in [
            "com.claudesk.app",
            "com.claudesk.app.dev2",
            "com.dev.claudesk",
        ] {
            let id = LinkIdentity::from_identifier(prod);
            assert_eq!(id, LinkIdentity::Prod, "{prod}");
            assert_eq!(id.default_port(), 47823);
            assert_eq!(id.wire(), "prod");
        }
    }
}
