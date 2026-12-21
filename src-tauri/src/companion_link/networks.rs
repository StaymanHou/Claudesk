//! The trusted-network rules (M21 WP5, arch §B / §G): which local networks the operator trusts,
//! and whether the network the Mac is on NOW is one of them. Pure: no lock, no I/O, no listener.
//! [`super::controller`] owns the state and calls in here; it persists when an [`Outcome`] says
//! the stored rows changed, and feeds [`Networks::is_current_trusted`] to the bind decision.
//!
//! ⚠️ A network is trusted from TWO sources: a stored `link.json` row with `trusted`, or the
//! "trust until I leave" temporary trust (the current network's id, never persisted). The
//! temporary trust ends in exactly two ways, both here:
//! - the network it was given for is no longer the current one ([`Networks::follow_current`]:
//!   a network change, no network, or the link turned off, which clears the current network);
//! - any operator action on that id: untrust, Keep, a name, Forget ([`Networks::take_temporary`]).
//!
//! A network is STORED only once the operator acts on it (AC 13: merely visiting stores nothing).

use super::net::LocalNetwork;
use super::store::TrustedNetwork;

/// The most characters a network's label keeps (the phone label's cap).
pub const NETWORK_LABEL_MAX_CHARS: usize = 64;

/// A network as the sheet shows it. `id` is the gateway MAC's hash: an identifier the commands
/// take back, never shown. ⚠️ Carries no address and no MAC.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NetworkView {
    pub id: String,
    pub label: String,
    pub subnet: String,
    pub trusted: bool,
    /// Stored in `link.json` (the operator trusted or named it once), so it can be forgotten.
    /// Always true for the other networks; for the current one, false until acted on.
    pub stored: bool,
    /// Trusted "until I leave": not stored, ends when the Mac leaves this network.
    pub temporary: bool,
}

/// What an operator action did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// The id named a network that exists (stored, current or trusted for now). `false` → the
    /// command answers "no longer known".
    pub known: bool,
    /// The stored rows were touched: write `link.json`.
    pub save: bool,
}

/// The networks, borrowed from the controller's state for one operation.
pub struct Networks<'a> {
    /// `link.json`'s rows, in stored order.
    pub rows: &'a mut Vec<TrustedNetwork>,
    /// "Trust until I leave": the current network's id, or `None`.
    pub temporary: &'a mut Option<String>,
    /// The local network as the poll last read it.
    pub current: Option<&'a LocalNetwork>,
}

impl Networks<'_> {
    /// THE trust rule the Wi-Fi listener binds on: the current network is trusted for good (a
    /// stored row) or for now (the temporary trust). `false` with no current network.
    pub fn is_current_trusted(&self) -> bool {
        self.current
            .is_some_and(|n| self.is_temporary(&n.id) || self.row(&n.id).is_some_and(|r| r.trusted))
    }

    /// Trust or untrust `id`. Trusting (or untrusting) the current network stores it. Unticking
    /// a temporary trust only ends it: nothing was stored, nothing is.
    pub fn trust(&mut self, id: &str, trusted: bool) -> Outcome {
        let was_temporary = self.take_temporary(id);
        if !trusted && was_temporary && self.row(id).is_none() {
            return Outcome {
                known: true,
                save: false,
            };
        }
        match self.row_or_store_current(id) {
            Some(row) => {
                row.trusted = trusted;
                Outcome {
                    known: true,
                    save: true,
                }
            }
            None => Outcome::default(),
        }
    }

    /// Name `id` (trimmed, at most [`NETWORK_LABEL_MAX_CHARS`] characters; empty = show its
    /// subnet). Naming the current network stores it, untrusted; naming a temporarily trusted
    /// one saves it, still trusted.
    pub fn label(&mut self, id: &str, label: &str) -> Outcome {
        let label: String = label.trim().chars().take(NETWORK_LABEL_MAX_CHARS).collect();
        let was_temporary = self.take_temporary(id);
        match self.row_or_store_current(id) {
            Some(row) => {
                row.label = label;
                if was_temporary {
                    row.trusted = true;
                }
                Outcome {
                    known: true,
                    save: true,
                }
            }
            None => Outcome::default(),
        }
    }

    /// "Trust until I leave": trust the CURRENT network for now, storing nothing. Refused
    /// (`known: false`) for an id that is not the current network, or one trusted for good.
    pub fn trust_until_leave(&mut self, id: &str) -> Outcome {
        let current = self.current.is_some_and(|n| n.id == id);
        let trusted_for_good = self.row(id).is_some_and(|r| r.trusted);
        if !current || trusted_for_good {
            return Outcome::default();
        }
        *self.temporary = Some(id.to_string());
        Outcome {
            known: true,
            save: false,
        }
    }

    /// Forget `id`'s stored row; forgetting the current network untrusts it too (and ends its
    /// temporary trust). `known` when a row was removed or a temporary trust ended.
    pub fn forget(&mut self, id: &str) -> Outcome {
        let was_temporary = self.take_temporary(id);
        let before = self.rows.len();
        self.rows.retain(|n| n.gateway_mac_sha256 != id);
        let removed = self.rows.len() != before;
        Outcome {
            known: removed || was_temporary,
            save: removed,
        }
    }

    /// Call after the current network changed (or was cleared). Ends a temporary trust that is
    /// not for the current network (the same network re-read with a new address keeps it), and
    /// gives the current network's stored row the subnet last seen (shown, never compared).
    /// `true` when a stored row changed.
    pub fn follow_current(&mut self) -> bool {
        let current_id = self.current.map(|n| n.id.as_str());
        if self.temporary.as_deref() != current_id {
            *self.temporary = None;
        }
        let Some(n) = self.current else {
            return false;
        };
        match self.rows.iter_mut().find(|t| t.gateway_mac_sha256 == n.id) {
            Some(row) if row.subnet != n.subnet => {
                row.subnet = n.subnet.clone();
                true
            }
            _ => false,
        }
    }

    /// The current network as the sheet shows it.
    pub fn current_view(&self) -> Option<NetworkView> {
        let n = self.current?;
        let temporary = self.is_temporary(&n.id);
        let row = self.row(&n.id);
        Some(NetworkView {
            id: n.id.clone(),
            label: row.map(|r| r.label.clone()).unwrap_or_default(),
            subnet: n.subnet.clone(),
            trusted: row.is_some_and(|r| r.trusted) || temporary,
            stored: row.is_some(),
            temporary,
        })
    }

    /// Every OTHER stored network, in stored order.
    pub fn other_views(&self) -> Vec<NetworkView> {
        let current_id = self.current.map(|n| n.id.as_str());
        self.rows
            .iter()
            .filter(|t| Some(t.gateway_mac_sha256.as_str()) != current_id)
            .map(|t| NetworkView {
                id: t.gateway_mac_sha256.clone(),
                label: t.label.clone(),
                subnet: t.subnet.clone(),
                trusted: t.trusted,
                stored: true,
                temporary: false,
            })
            .collect()
    }

    fn is_temporary(&self, id: &str) -> bool {
        self.temporary.as_deref() == Some(id)
    }

    /// End `id`'s temporary trust (every operator action on `id` does); `true` when it was the
    /// one trusted for now.
    fn take_temporary(&mut self, id: &str) -> bool {
        let was = self.is_temporary(id);
        if was {
            *self.temporary = None;
        }
        was
    }

    fn row(&self, id: &str) -> Option<&TrustedNetwork> {
        self.rows.iter().find(|t| t.gateway_mac_sha256 == id)
    }

    /// The stored row for `id`, adding the CURRENT network as an untrusted row the first time
    /// the operator acts on it. `None` for an id that is neither stored nor current.
    fn row_or_store_current(&mut self, id: &str) -> Option<&mut TrustedNetwork> {
        let at = match self.rows.iter().position(|t| t.gateway_mac_sha256 == id) {
            Some(i) => i,
            None => {
                let current = self.current.filter(|n| n.id == id)?;
                self.rows.push(TrustedNetwork {
                    gateway_mac_sha256: current.id.clone(),
                    subnet: current.subnet.clone(),
                    label: String::new(),
                    trusted: false,
                });
                self.rows.len() - 1
            }
        };
        self.rows.get_mut(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn net(id: &str, subnet: &str) -> LocalNetwork {
        LocalNetwork {
            iface: "en0".into(),
            addr: Ipv4Addr::new(192, 0, 2, 10),
            subnet: subnet.into(),
            id: id.into(),
        }
    }

    fn row(id: &str, trusted: bool) -> TrustedNetwork {
        TrustedNetwork {
            gateway_mac_sha256: id.into(),
            subnet: "192.0.2.0/24".into(),
            label: String::new(),
            trusted,
        }
    }

    /// The state one operation runs against; `run` borrows it as a [`Networks`].
    struct S {
        rows: Vec<TrustedNetwork>,
        temporary: Option<String>,
        current: Option<LocalNetwork>,
    }

    impl S {
        fn new(rows: Vec<TrustedNetwork>, temporary: Option<&str>, current: Option<&str>) -> S {
            S {
                rows,
                temporary: temporary.map(String::from),
                current: current.map(|id| net(id, "192.0.2.0/24")),
            }
        }
        fn run<R>(&mut self, f: impl FnOnce(&mut Networks<'_>) -> R) -> R {
            f(&mut Networks {
                rows: &mut self.rows,
                temporary: &mut self.temporary,
                current: self.current.as_ref(),
            })
        }
        fn trusted(&mut self) -> bool {
            self.run(|n| n.is_current_trusted())
        }
    }

    const KNOWN_SAVED: Outcome = Outcome {
        known: true,
        save: true,
    };
    const KNOWN_ONLY: Outcome = Outcome {
        known: true,
        save: false,
    };
    const UNKNOWN: Outcome = Outcome {
        known: false,
        save: false,
    };

    #[test]
    fn the_current_network_is_trusted_by_a_stored_row_or_the_temporary_trust_only() {
        // (stored rows, temporary, current, trusted?)
        type Case = (
            Vec<TrustedNetwork>,
            Option<&'static str>,
            Option<&'static str>,
            bool,
        );
        let cases: Vec<Case> = vec![
            (vec![row("a", true)], None, Some("a"), true),
            (vec![row("a", false)], None, Some("a"), false),
            (vec![], Some("a"), Some("a"), true),
            (vec![row("a", false)], Some("a"), Some("a"), true),
            (vec![row("b", true)], None, Some("a"), false),
            (vec![row("a", true)], Some("a"), None, false),
            (vec![], None, Some("a"), false),
        ];
        for (rows, temp, cur, want) in cases {
            let mut s = S::new(rows.clone(), temp, cur);
            assert_eq!(
                s.trusted(),
                want,
                "rows {rows:?} temp {temp:?} current {cur:?}"
            );
        }
    }

    #[test]
    fn trusting_the_current_network_stores_it_and_untrusting_keeps_the_row() {
        let mut s = S::new(vec![], None, Some("a"));
        assert_eq!(s.run(|n| n.trust("a", true)), KNOWN_SAVED);
        assert_eq!(s.rows, vec![row("a", true)]);
        assert!(s.trusted());
        assert_eq!(s.run(|n| n.trust("a", false)), KNOWN_SAVED);
        assert_eq!(s.rows, vec![row("a", false)]);
        assert!(!s.trusted());
    }

    #[test]
    fn trusting_a_stored_other_network_works_and_an_unknown_id_is_refused() {
        let mut s = S::new(vec![row("b", false)], None, Some("a"));
        assert_eq!(s.run(|n| n.trust("b", true)), KNOWN_SAVED);
        assert!(s.rows[0].trusted);
        assert_eq!(s.run(|n| n.trust("zz", true)), UNKNOWN);
        assert_eq!(s.rows.len(), 1, "an unknown id stores nothing");
    }

    #[test]
    fn unticking_a_temporary_only_trust_ends_it_and_stores_nothing() {
        let mut s = S::new(vec![], Some("a"), Some("a"));
        assert_eq!(s.run(|n| n.trust("a", false)), KNOWN_ONLY);
        assert!(s.rows.is_empty());
        assert_eq!(s.temporary, None);
        assert!(!s.trusted());
    }

    #[test]
    fn keeping_a_temporary_trust_stores_it_trusted_for_good() {
        let mut s = S::new(vec![], Some("a"), Some("a"));
        assert_eq!(s.run(|n| n.trust("a", true)), KNOWN_SAVED);
        assert_eq!(s.rows, vec![row("a", true)]);
        assert_eq!(s.temporary, None);
        assert!(s.trusted());
    }

    #[test]
    fn naming_the_current_network_stores_it_untrusted_trimmed_and_capped() {
        let mut s = S::new(vec![], None, Some("a"));
        let long = format!("  {}  ", "x".repeat(NETWORK_LABEL_MAX_CHARS + 5));
        assert_eq!(s.run(|n| n.label("a", &long)), KNOWN_SAVED);
        assert_eq!(s.rows.len(), 1);
        assert!(!s.rows[0].trusted);
        assert_eq!(s.rows[0].label, "x".repeat(NETWORK_LABEL_MAX_CHARS));
        assert_eq!(s.run(|n| n.label("zz", "x")), UNKNOWN);
    }

    #[test]
    fn naming_a_temporarily_trusted_network_saves_it_still_trusted() {
        let mut s = S::new(vec![], Some("a"), Some("a"));
        assert_eq!(s.run(|n| n.label("a", "home")), KNOWN_SAVED);
        assert_eq!(s.temporary, None);
        assert!(s.rows[0].trusted && s.rows[0].label == "home");
        assert!(s.trusted());
    }

    #[test]
    fn trust_until_leave_only_for_the_current_network_not_trusted_for_good() {
        let mut s = S::new(vec![row("a", true), row("b", false)], None, Some("b"));
        assert_eq!(s.run(|n| n.trust_until_leave("a")), UNKNOWN, "not current");
        assert_eq!(s.run(|n| n.trust_until_leave("b")), KNOWN_ONLY);
        assert_eq!(s.temporary.as_deref(), Some("b"));
        assert_eq!(
            s.rows,
            vec![row("a", true), row("b", false)],
            "stores nothing"
        );
        assert!(s.trusted());

        let mut s = S::new(vec![row("a", true)], None, Some("a"));
        assert_eq!(
            s.run(|n| n.trust_until_leave("a")),
            UNKNOWN,
            "trusted for good"
        );
        assert_eq!(s.temporary, None);
    }

    #[test]
    fn forget_removes_the_row_and_ends_a_temporary_trust() {
        let mut s = S::new(vec![row("a", true), row("b", true)], None, Some("a"));
        assert_eq!(s.run(|n| n.forget("a")), KNOWN_SAVED);
        assert_eq!(s.rows, vec![row("b", true)]);
        assert!(!s.trusted(), "forgetting the current network untrusts it");

        let mut s = S::new(vec![], Some("a"), Some("a"));
        assert_eq!(s.run(|n| n.forget("a")), KNOWN_ONLY);
        assert_eq!(s.temporary, None);
        assert!(!s.trusted());

        let mut s = S::new(vec![row("b", true)], None, Some("a"));
        assert_eq!(s.run(|n| n.forget("zz")), UNKNOWN);
    }

    #[test]
    fn an_action_on_another_id_leaves_the_temporary_trust_alone() {
        let mut s = S::new(vec![row("b", false)], Some("a"), Some("a"));
        s.run(|n| n.trust("b", true));
        s.run(|n| n.label("b", "x"));
        s.run(|n| n.forget("b"));
        assert_eq!(s.temporary.as_deref(), Some("a"));
    }

    #[test]
    fn following_the_current_network_keeps_the_temporary_trust_only_while_on_it() {
        // The same network re-read with a new address keeps it.
        let mut s = S::new(vec![], Some("a"), Some("a"));
        s.current = Some(LocalNetwork {
            addr: Ipv4Addr::new(192, 0, 2, 99),
            ..net("a", "192.0.2.0/24")
        });
        assert!(!s.run(|n| n.follow_current()));
        assert_eq!(s.temporary.as_deref(), Some("a"));
        assert!(s.trusted());

        // Another network ends it, and coming back does not restore it.
        s.current = Some(net("b", "198.51.100.0/24"));
        s.run(|n| n.follow_current());
        assert_eq!(s.temporary, None);
        s.current = Some(net("a", "192.0.2.0/24"));
        s.run(|n| n.follow_current());
        assert!(!s.trusted());

        // No network (or the link off, which clears it) ends it too.
        let mut s = S::new(vec![], Some("a"), None);
        s.run(|n| n.follow_current());
        assert_eq!(s.temporary, None);
    }

    #[test]
    fn following_the_current_network_refreshes_its_stored_subnet_only() {
        let mut s = S::new(vec![row("a", true), row("b", true)], None, None);
        s.current = Some(net("a", "10.0.0.0/8"));
        assert!(s.run(|n| n.follow_current()), "the row changed");
        assert_eq!(s.rows[0].subnet, "10.0.0.0/8");
        assert_eq!(s.rows[1].subnet, "192.0.2.0/24");
        assert!(!s.run(|n| n.follow_current()), "unchanged the second time");
        s.current = Some(net("unstored", "10.0.0.0/8"));
        assert!(!s.run(|n| n.follow_current()), "visiting stores nothing");
        assert_eq!(s.rows.len(), 2);
    }

    #[test]
    fn the_views_split_the_current_network_from_the_other_stored_ones() {
        let mut stored_a = row("a", false);
        stored_a.label = "office".into();
        let mut s = S::new(vec![stored_a, row("b", true)], Some("a"), Some("a"));
        let (current, others) = s.run(|n| (n.current_view(), n.other_views()));
        assert_eq!(
            current,
            Some(NetworkView {
                id: "a".into(),
                label: "office".into(),
                subnet: "192.0.2.0/24".into(),
                trusted: true,
                stored: true,
                temporary: true,
            })
        );
        assert_eq!(others.len(), 1);
        assert_eq!(others[0].id, "b");
        assert!(others[0].stored && others[0].trusted && !others[0].temporary);

        let mut s = S::new(vec![], None, Some("c"));
        let current = s.run(|n| n.current_view()).expect("current");
        assert!(!current.stored && !current.trusted && current.label.is_empty());
        let mut s = S::new(vec![row("b", true)], None, None);
        assert_eq!(s.run(|n| n.current_view()), None);
        assert_eq!(s.run(|n| n.other_views()).len(), 1);
    }
}
