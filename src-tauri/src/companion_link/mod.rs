//! The companion link (M21): the operator's paired phone reaches Claudesk over a pinned
//! mutual-TLS 1.3 link that Claudesk owns.
//!
//! Design authority: `workflow-system/product/arch/companion-link.md` (§A–§H). This module is the
//! Rust half (§A): the network, the crypto, the pins and the status stream. Everything that is
//! frontend state (drafts, the Prompt editor, the picker, the per-workspace focus record) is
//! routed to the webview and answered there (WP4), never re-implemented here.
//!
//! ⚠️ This is Claudesk's FIRST inbound network listener, so the module's rules are the whole
//! security gate (`arch/security-posture.md` → "Inbound network link"):
//! - **Off by default, nothing bound** until the link is on AND (paired OR pairing open) AND the
//!   link key is readable (§B).
//! - **A pinned certificate proves nothing without the TLS 1.3 signature check**: the verifier
//!   delegates it to the provider and never returns an unchecked assertion (§D, [`tls`]).
//! - **A key read that fails never regenerates the key** (§C, [`store::keystore`]).
//! - **No address, fingerprint, pairing code, phone label or delivered text in any log line**:
//!   counts and message types only (§H).
//!
//! WP2 Phase 1: [`identity`], [`store`] and [`tls`]. Phase 2: [`pairing`], [`protocol`],
//! [`server`], [`net`] and the [`controller`] that owns the state and the listener. Phase 3:
//! the read side and the Tauri commands.

pub mod bridge;
pub mod commands;
pub mod controller;
pub mod error;
pub mod identity;
pub mod log;
pub mod net;
pub mod networks;
pub mod pairing;
pub mod projects;
pub mod protocol;
pub mod pushes;
pub mod read_side;
pub mod remote_session;
pub mod server;
pub mod startup;
pub mod store;
pub mod tls;
pub mod window;
