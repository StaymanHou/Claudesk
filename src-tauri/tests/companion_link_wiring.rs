//! Guard: the companion link is WIRED into the app (M21 WP2).
//!
//! The link's own tests drive the controller and the server directly, so they stay green if
//! `lib.rs` stops calling `companion_link::commands::install` (no listener, no status
//! subscriber, no poll: the link silently never exists) or forgets to register a command (the
//! build passes; WP3's Phone sheet fails at `invoke` time with "command not found"). WP2's live
//! check saw both work once; this keeps them working.
//!
//! Both checks parse the real sources with `syn`, so a comment or a string that names the
//! function cannot satisfy them (`docs/lessons/source-text-guards.md`): the install check needs a
//! CALL expression, and macro token streams carry no comments.

use std::collections::BTreeSet;
use std::path::PathBuf;

use syn::visit::Visit;

fn src(rel: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()))
}

/// The names of the `#[tauri::command]` fns in `companion_link/commands.rs`.
fn link_commands() -> BTreeSet<String> {
    let file = syn::parse_file(&src("src/companion_link/commands.rs")).expect("parse commands.rs");
    file.items
        .iter()
        .filter_map(|item| match item {
            syn::Item::Fn(f)
                if f.attrs.iter().any(|a| {
                    let segs: Vec<String> = a
                        .path()
                        .segments
                        .iter()
                        .map(|s| s.ident.to_string())
                        .collect();
                    segs == ["tauri", "command"]
                }) =>
            {
                Some(f.sig.ident.to_string())
            }
            _ => None,
        })
        .collect()
}

/// Every `generate_handler![…]` macro's tokens in `lib.rs`, and every call path.
#[derive(Default)]
struct LibFacts {
    handler_tokens: Vec<String>,
    call_paths: Vec<String>,
}

impl<'ast> Visit<'ast> for LibFacts {
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        if m.path
            .segments
            .last()
            .map(|s| s.ident == "generate_handler")
            == Some(true)
        {
            self.handler_tokens
                .push(m.tokens.to_string().replace(' ', ""));
        }
        syn::visit::visit_macro(self, m);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = call.func.as_ref() {
            let path: Vec<String> = p
                .path
                .segments
                .iter()
                .map(|s| s.ident.to_string())
                .collect();
            self.call_paths.push(path.join("::"));
        }
        syn::visit::visit_expr_call(self, call);
    }
}

fn lib_facts() -> LibFacts {
    let file = syn::parse_file(&src("src/lib.rs")).expect("parse lib.rs");
    let mut facts = LibFacts::default();
    facts.visit_file(&file);
    facts
}

#[test]
fn every_companion_link_command_is_registered_in_generate_handler() {
    let commands = link_commands();
    // Positive control: the parser found the commands (an empty set would pass vacuously).
    assert!(
        commands.len() >= 10,
        "expected the companion link's commands, found {commands:?}"
    );
    let facts = lib_facts();
    assert_eq!(
        facts.handler_tokens.len(),
        1,
        "one generate_handler! in lib.rs"
    );
    let handler = &facts.handler_tokens[0];
    let missing: Vec<&String> = commands
        .iter()
        .filter(|c| {
            !handler.contains(&format!("companion_link::commands::{c},"))
                && !handler.ends_with(&format!("companion_link::commands::{c}"))
        })
        .collect();
    assert!(
        missing.is_empty(),
        "companion_link commands not registered in lib.rs generate_handler!: {missing:?}"
    );
}

#[test]
fn lib_setup_installs_the_companion_link() {
    let facts = lib_facts();
    // Positive control: the visitor sees calls at all (a broken walk would see none).
    assert!(
        facts
            .call_paths
            .iter()
            .any(|p| p.ends_with("init_registry")),
        "the call walk found no known setup call: {:?}",
        facts.call_paths.len()
    );
    assert!(
        facts
            .call_paths
            .iter()
            .any(|p| p == "companion_link::commands::install"),
        "lib.rs no longer CALLS companion_link::commands::install: the link would never start"
    );
}
