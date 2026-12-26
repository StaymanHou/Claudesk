//! Guard: no SYNCHRONOUS `#[tauri::command]` may reach a blocking call.
//!
//! ## Why
//!
//! Tauri 2 dispatches a sync command on the **main thread**, so any blocking work reached from
//! one freezes the whole UI. The P1 of 2026-08-25 was exactly this. Before the fix at `f998fd5`,
//! `cc_kill` → `SessionRegistry::kill` → `PtyCcSession::kill` → `poll_reaped` → `thread::sleep`,
//! and a slow reap froze the app. Nothing else in the gate could see the class. The incident's
//! own regression tests pin only the two sites that broke.
//!
//! ## Why it is TRANSITIVE
//!
//! ⚠️ The pre-fix `cc_kill` BODY contains no blocking token; the sleep is three calls down. A
//! body-scoped scan would pass the incident that motivated this guard. So every fn and method in
//! the crate is parsed into `name → called names`, and a fn is blocking if it calls a SEED or a
//! crate fn that is itself blocking.
//!
//! ## How names resolve, and which way it errs
//!
//! Calls are matched by their final name only (`reg.kill()` and `session.kill()` both mean "any
//! crate fn named `kill`"). That is deliberately an OVER-approximation: a collision produces a
//! false POSITIVE, which lands in [`LEDGER`] with a stated reason, never a silent pass. `syn`
//! parses call EXPRESSIONS, so a comment or string that names `thread::sleep` is invisible here
//! (the call-vs-mention failure `stale_dead_code_allows.rs` records for greps).
//!
//! ## What is cut
//!
//! The CLOSURE and `async` block arguments of the spawn calls in [`SPAWN_BOUNDARIES`] are not
//! walked. Blocking work handed to a WORKER thread is the fix, so today's `cc_kill` must not flag.
//! Every other argument, and the receiver, is evaluated on the caller's thread and IS walked: a
//! crate fn that happens to be called `spawn` (`Drain::spawn(pipe, &stop)`) cuts nothing.
//!
//! ⚠️ `run_on_main_thread` is deliberately NOT a boundary. A sync command already runs on the
//! main thread, so a closure it marshals there runs on the main thread too and freezes the UI
//! just the same. Cutting it would exempt a real freeze: a
//! `run_on_main_thread(|| thread::sleep(..))` mutant passed while it was a boundary.
//!
//! `tokio::time::sleep(..)`, written with that full path, is not a call of the `sleep` seed: it
//! only builds a future, and awaiting that parks a task, never a thread ([`is_async_sleep`]).
//! ⚠️ Write the full path. The scan does not resolve `use`, so a bare `sleep(..)` still counts as a
//! thread sleep, and one behind a shared fn name flags unrelated commands (a companion-link pause
//! once flagged two profile commands through the name `install`).
//!
//! ## What this does NOT cover (stated so it is not assumed)
//!
//! - **A lock held across a main-thread marshal**: the incident's second fault, `tray::reconcile`
//!   holding `state.icon` across `set_icon_with_as_template`. Contention and marshalling are not
//!   calls a name graph can see, so that shape still needs review.
//! - **Calls inside macro invocations**, such as a seed written inside `format!(..)` args. `syn`
//!   does not expand macros.
//! - **Bounded local IO** (`std::fs`, `git2`) is not a seed. That is a deliberate scope choice,
//!   recorded with its measurement in the paydown-2026-09-23 WP9 archive, not an oversight.
//! - **Trait-object and generic dispatch** resolve by method name like everything else, which
//!   over-approximates. They are never "unknown, therefore safe".
//! - **The body of an `async` command is NOT scanned.** It runs on an async-runtime worker, not the
//!   main thread, so the seed rule does not apply to it. Instead every async command must appear in
//!   [`ASYNC_COMMANDS`] with the reason its body may block a worker (or why it does not). That
//!   reason is reviewed by a human, not checked: a blocking call added LATER to a listed async
//!   command, outside its `spawn_blocking`, is not seen. A `#[tauri::command(async)]` sync body
//!   that waits without a bound is the shape this gap shipped once
//!   (`workflow_uninstall_dry_run`, fixed at paydown 2026-11-04 WP4).
//! - **A fn passed as a VALUE** and called through a local name
//!   (`let pause: fn(Duration) = thread::sleep; pause(..)`) is NOT seen. The call resolves to the
//!   local name, not to the fn it holds.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use syn::visit::Visit;

/// Sync commands the guard flags that a human looked at and ACCEPTED, each with its reason.
///
/// ⚠️ Two guards over this table (the one-directional-guard trap, `CLAUDE.md` entry 13):
/// - an unledgered blocking command fails, and
/// - an entry that no longer flags, or names no command, ALSO fails.
///
/// So the table cannot outlive the reason it records.
const LEDGER: &[(&str, &str)] = &[
    // False positives: `status` here is git2's `StatusEntry::status()` / `DiffDelta::status()`
    // accessor, not `Command::status()`. The git2 work itself is bounded local IO (~10ms for
    // `git status` on this 1006-file repo, measured at paydown WP9), which is not a seed.
    (
        "git_changed_files",
        "false positive: git2 `.status()` accessor",
    ),
    (
        "git_commit_diff",
        "false positive: git2 `.status()` accessor",
    ),
    (
        "git_file_hunks",
        "false positive: git2 `.status()` accessor",
    ),
    (
        "git_file_statuses",
        "false positive: git2 `.status()` accessor",
    ),
    // Real, and accepted: the confirmed quit joins one kill thread per session. The joins run
    // in PARALLEL, so the wait is bounded by the slowest single kill, and the window is about to
    // close anyway. Waiting is the point: an un-joined kill could be cut short by `app.exit(0)`.
    // ⚠️ The bound is NOT one `DEFAULT_KILL_TIMING` window (~800ms) once a REMOTE session is
    // open (M17 WP3/WP4). A remote kill runs two close-path ssh execs around that window: the
    // copy-mode cancel (≤ `remote_link::EXEC_TIMEOUT_MS`, 10 s) and `end_session` (≤
    // `END_POLLS` × 0.2 s + 10 s ≈ 15 s), plus up to the 2 s reap window if its terminal just ended.
    // - Link NOT Up (Lost / Connecting / none, the usual link-down quit): neither exec runs
    //   (`LinkRegistry::close_exec`'s gate), so the kill costs the local window + reap only.
    // - Link Up but its master just died (a stale Up): the execs ride the master only
    //   (`NO_DIRECT_FALLBACK`) and fail at once instead of connecting directly.
    // - Link Up, master alive, network gone (until keep-alive notices, ~45 s): each exec can wait
    //   its full timeout, so the worst case is ~27 s. Not bounded tighter today.
    // Still bounded, still on the terminal path.
    (
        "quit_now",
        "accepted: bounded, parallel kill joins on the terminal quit path",
    ),
];

/// Every `async` command, each with the reason it is async and what its body does on the
/// runtime worker. Async bodies are exempt from the seed scan (see the module doc), so this table
/// is where each one is accounted for.
///
/// ⚠️ Guarded both ways (the one-directional-guard trap, `CLAUDE.md` entry 13):
/// - an async command missing from the table fails, so a new one must state its reason;
/// - an entry whose command is sync again, or does not exist, fails. That half keeps an async
///   command async when its cost is work the seed scan cannot see: CPU-bound work, or a
///   subprocess inside an external crate.
const ASYNC_COMMANDS: &[(&str, &str)] = &[
    (
        "companion_remote_session",
        "reads one small file (again for ~300 ms while it cannot be read) and writes to the PTY, \
         holding that session's gate across both; the work runs on `on_blocking_worker`",
    ),
    (
        "companion_projects",
        "reads the project list and asks the disk about each project's folder and its parent, which macOS may hold up \
         behind a permission prompt; the work runs on `on_blocking_worker`",
    ),
    (
        "companion_create_folder",
        "the same read, then one `create_dir`; the work runs on `on_blocking_worker`",
    ),
    (
        "companion_list_folders",
        "the same read, then one folder listing; the work runs on `on_blocking_worker`",
    ),
    (
        "companion_await_ready",
        "polls a starting session's records for up to its deadline (seconds) and may type into it; \
         the work runs on `on_blocking_worker`",
    ),
    (
        "agent_availability",
        "its first call may exec `<cli> --version` (bounded at 5 s, M19 WP4); the work runs on \
         `on_blocking_worker`",
    ),
    (
        "time_analytics_query",
        "CPU-bound: the Day build ran ~600 ms on a 14-day window (analytics-week-export P2.1c); \
         the work runs on `on_blocking_worker`",
    ),
    (
        "trash_path",
        "`trash::delete` asks the Finder over `osascript` inside the crate, >7 s measured \
         (M16.5 WP5); the work runs on `on_blocking_worker`",
    ),
    (
        "profile_delete",
        "a Trash move through the Finder, unbounded; the work runs on `on_blocking_worker`",
    ),
    (
        "workflow_uninstall_dry_run",
        "waits on `uninstall.sh --dry-run` up to `DRY_RUN_DEADLINE` (60 s); the work runs on \
         `on_blocking_worker`",
    ),
    (
        "workflow_remote_uninstall_preview",
        "M18 WP7: two observe execs + `uninstall.sh --dry-run` over the host's master, each up to \
         `EXEC_TIMEOUT_MS`; the work runs on `on_blocking_worker`",
    ),
    (
        "clipboard_write",
        "M18 WP2.5: waits on `pbcopy` up to `WRITE_TIMEOUT_MS` (5 s) via `run_captured`; the work \
         runs on `on_blocking_worker`",
    ),
    (
        "supervisor_adjudicate",
        "waits on `claude -p` up to `timeout_ms`; the work runs on `on_blocking_worker`",
    ),
    (
        "docs_list",
        "M17 WP7: routed by target; a remote list is one exec over the host's master (up to \
         `remote_fs::LIST_TIMEOUT_MS`). Both branches run on `on_blocking_worker`",
    ),
    (
        "docs_read",
        "M17 WP7: routed by target; a remote read moves up to `REMOTE_READ_MAX_BYTES` over the \
         master (up to `remote_fs::READ_TIMEOUT_MS`). Both branches run on `on_blocking_worker`",
    ),
    (
        "docs_stat",
        "M17 WP7: routed by target (Recycle's baseline); a remote stat is one exec over the master \
         (up to `remote_fs::LIST_TIMEOUT_MS`). Both branches run on `on_blocking_worker`",
    ),
    (
        "remote_poll_catch_up",
        "M17 WP7 P3.verify-human.2: waits for the host poll worker's next tick (the worker runs the \
         exec, not this command), bounded by `CATCH_UP_TIMEOUT`; the wait runs on `on_blocking_worker`",
    ),
    (
        "remote_open_check",
        "brings up the host link and runs a `test -d` over it (up to `LINK_UP_TIMEOUT` + \
         `EXEC_TIMEOUT_MS`); the work runs on `on_blocking_worker`",
    ),
    (
        "remote_substrate_refresh",
        "M18 WP5 Settings → Remote hosts: one exec over an already-Up master (up to \
         `EXEC_TIMEOUT_MS`; it never brings a link up); the work runs on `on_blocking_worker`",
    ),
    (
        "remote_bypass_refresh",
        "M18 WP6 Recycle: one exec over an already-Up master (up to `EXEC_TIMEOUT_MS`; it \
         never brings a link up); the work runs on `on_blocking_worker`",
    ),
    (
        "remote_end_session",
        "M17 WP5 dialogs: brings up the host link and ends the tmux session over it (up to \
         `LINK_UP_TIMEOUT` + the end's polls); the work runs on `on_blocking_worker`",
    ),
    (
        "cc_inject",
        "a remote session waits (one ssh exec, up to `READY_POLLS` x 0.2 s + `EXEC_TIMEOUT_MS`) for \
         the pane's readiness before the write; the work runs on `on_blocking_worker`",
    ),
    (
        "cc_spawn_remote",
        "brings up the host link before the (non-blocking) PTY spawn; the work, including the \
         registry lock, runs on `on_blocking_worker`",
    ),
    (
        "supervisor_activity_append",
        "one bounded local file append, on the worker directly",
    ),
    (
        "supervisor_activity_read",
        "reads up to two 5 MiB log generations, bounded, on the worker directly",
    ),
    (
        "remote_preflight",
        "two one-shot `ssh` execs, each up to `EXEC_TIMEOUT_MS` (30 s) (M17 WP2); the work runs \
         on `on_blocking_worker`",
    ),
    (
        "add_remote_project",
        "the same `ssh` preflight, then one `projects.json` write (M17 WP2); the work runs on \
         `on_blocking_worker`",
    ),
    (
        "updater_check",
        "awaits the updater plugin's async HTTP check; nothing blocks the worker",
    ),
    (
        "updater_apply",
        "awaits the async download; the bundle install that follows runs once, at the user's \
         request, just before the relaunch",
    ),
];

/// A call whose final segment is one of these, at one of these arities, is blocking.
/// `None` means any arity. The arity is what tells `handle.join()` (0 args, blocks) apart from
/// `path.join(x)` (1 arg, does not), and `child.wait()` apart from nothing else that collides.
const SEEDS: &[(&str, Option<usize>)] = &[
    ("sleep", None),
    ("join", Some(0)),
    ("wait", None),
    ("wait_with_output", Some(0)),
    ("wait_timeout", None),
    ("recv", Some(0)),
    ("recv_timeout", Some(1)),
    ("output", Some(0)),
    ("status", Some(0)),
    ("block_on", None),
];

/// Calls whose closure arguments run on a WORKER thread. Not `run_on_main_thread`; see the module
/// doc, "What is cut". `on_blocking_worker` is the crate's one hop onto the blocking pool
/// (`blocking.rs`), which every async command now calls instead of `spawn_blocking` directly.
const SPAWN_BOUNDARIES: &[&str] = &["spawn", "spawn_blocking", "on_blocking_worker"];

#[derive(Default)]
struct FnFacts {
    /// Names this fn calls (crate-resolution happens later).
    calls: BTreeSet<String>,
    /// Seeds this fn calls directly.
    seeds: BTreeSet<String>,
}

struct CallCollector<'a> {
    facts: &'a mut FnFacts,
}

impl CallCollector<'_> {
    fn record(&mut self, name: String, arity: usize) {
        if SEEDS
            .iter()
            .any(|(s, a)| *s == name && a.is_none_or(|a| a == arity))
        {
            self.facts.seeds.insert(name.clone());
        }
        self.facts.calls.insert(name);
    }
}

/// Whether `path` is `tokio::time::sleep` spelled in full (module doc, "What is cut").
fn is_async_sleep(path: &syn::Path) -> bool {
    path.segments
        .iter()
        .map(|s| s.ident.to_string())
        .eq(["tokio", "time", "sleep"])
}

/// Whether `arg` is code handed to another thread (a closure or an `async` block), as opposed to
/// a value the caller evaluates before the call.
fn runs_elsewhere(arg: &syn::Expr) -> bool {
    matches!(arg, syn::Expr::Closure(_) | syn::Expr::Async(_))
}

impl CallCollector<'_> {
    /// Walk a spawn call's arguments, skipping only the ones that run on the worker.
    fn visit_spawn_args(&mut self, args: &syn::punctuated::Punctuated<syn::Expr, syn::Token![,]>) {
        for arg in args {
            if !runs_elsewhere(arg) {
                self.visit_expr(arg);
            }
        }
    }
}

impl<'ast> Visit<'ast> for CallCollector<'_> {
    fn visit_expr_call(&mut self, node: &'ast syn::ExprCall) {
        if let syn::Expr::Path(p) = &*node.func {
            if let Some(seg) = p.path.segments.last() {
                let name = seg.ident.to_string();
                if !is_async_sleep(&p.path) {
                    self.record(name.clone(), node.args.len());
                }
                if SPAWN_BOUNDARIES.contains(&name.as_str()) {
                    self.visit_spawn_args(&node.args);
                    return;
                }
            }
        }
        syn::visit::visit_expr_call(self, node);
    }

    fn visit_expr_method_call(&mut self, node: &'ast syn::ExprMethodCall) {
        let name = node.method.to_string();
        self.record(name.clone(), node.args.len());
        if SPAWN_BOUNDARIES.contains(&name.as_str()) {
            self.visit_expr(&node.receiver);
            self.visit_spawn_args(&node.args);
            return;
        }
        syn::visit::visit_expr_method_call(self, node);
    }

    // Nested fn items are collected as fns of their own, not as calls of the parent.
    fn visit_item_fn(&mut self, _: &'ast syn::ItemFn) {}
}

/// Whether an item is compiled ONLY under test: the crate's one rule, shared by path (an
/// integration test cannot reach the crate's `#[cfg(test)]` modules).
// The source-guard helpers this file does not call are unused here, not dead.
#[allow(dead_code)]
#[path = "../src/test_support.rs"]
mod test_support;
use test_support::is_cfg_test;

/// The file a `#[path = "…"]` attribute names, if the item carries one.
fn path_attr(attrs: &[syn::Attribute]) -> Option<String> {
    attrs.iter().find_map(|a| match &a.meta {
        syn::Meta::NameValue(nv) if nv.path.is_ident("path") => match &nv.value {
            syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(s),
                ..
            }) => Some(s.value()),
            _ => None,
        },
        _ => None,
    })
}

struct Command {
    file: PathBuf,
    name: String,
}

#[derive(Default)]
struct Crate {
    fns: HashMap<String, Vec<FnFacts>>,
    commands: Vec<Command>,
    /// Commands exempted from the seed scan because they are `async` (for the anti-vacuity total
    /// and [`ASYNC_COMMANDS`]).
    async_commands: Vec<String>,
}

impl Crate {
    fn add_fn(&mut self, name: String, body: &syn::Block) -> &FnFacts {
        let mut facts = FnFacts::default();
        CallCollector { facts: &mut facts }.visit_block(body);
        let v = self.fns.entry(name).or_default();
        v.push(facts);
        v.last().expect("just pushed")
    }

    fn add_items(&mut self, file: &Path, items: &[syn::Item], skip_files: &mut HashSet<PathBuf>) {
        for item in items {
            match item {
                syn::Item::Fn(f) if !is_cfg_test(&f.attrs) => {
                    let name = f.sig.ident.to_string();
                    let command = f.attrs.iter().find(|a| {
                        a.path()
                            .segments
                            .last()
                            .is_some_and(|s| s.ident == "command")
                    });
                    self.add_fn(name.clone(), &f.block);
                    self.add_nested(file, &f.block, skip_files);
                    if let Some(attr) = command {
                        let async_attr = attr
                            .meta
                            .require_list()
                            .map(|l| l.tokens.to_string().contains("async"))
                            .unwrap_or(false);
                        if f.sig.asyncness.is_some() || async_attr {
                            self.async_commands.push(name);
                        } else {
                            self.commands.push(Command {
                                file: file.to_path_buf(),
                                name,
                            });
                        }
                    }
                }
                syn::Item::Impl(i) if !is_cfg_test(&i.attrs) => {
                    for ii in &i.items {
                        if let syn::ImplItem::Fn(m) = ii {
                            if !is_cfg_test(&m.attrs) {
                                self.add_fn(m.sig.ident.to_string(), &m.block);
                                self.add_nested(file, &m.block, skip_files);
                            }
                        }
                    }
                }
                syn::Item::Trait(t) if !is_cfg_test(&t.attrs) => {
                    for ti in &t.items {
                        if let syn::TraitItem::Fn(m) = ti {
                            if let Some(body) = &m.default {
                                self.add_fn(m.sig.ident.to_string(), body);
                                self.add_nested(file, body, skip_files);
                            }
                        }
                    }
                }
                syn::Item::Mod(m) => {
                    if is_cfg_test(&m.attrs) {
                        // An out-of-line `#[cfg(test)] mod x;` names a file that is test-only.
                        if m.content.is_none() {
                            let dir = module_dir(file);
                            skip_files.insert(dir.join(format!("{}.rs", m.ident)));
                            skip_files.insert(dir.join(m.ident.to_string()).join("mod.rs"));
                            // M18 WP7: a `#[path = "x_tests.rs"] mod tests;` names ITS file, relative
                            // to the declaring file's directory. Without this the scan read
                            // `remote_runner_tests.rs` / `remote_ops_tests.rs` as production code,
                            // and a test helper named like a production fn (`head`) put a test-only
                            // `Command::output` on `git_recent_commits`' chain.
                            if let Some(p) = path_attr(&m.attrs) {
                                if let Some(parent) = file.parent() {
                                    skip_files.insert(parent.join(p));
                                }
                            }
                        }
                        continue;
                    }
                    if let Some((_, inner)) = &m.content {
                        self.add_items(file, inner, skip_files);
                    }
                }
                _ => {}
            }
        }
    }

    /// Fn items declared INSIDE a fn body are fns in their own right.
    fn add_nested(&mut self, file: &Path, block: &syn::Block, skip: &mut HashSet<PathBuf>) {
        let items: Vec<syn::Item> = block
            .stmts
            .iter()
            .filter_map(|s| match s {
                syn::Stmt::Item(i) => Some(i.clone()),
                _ => None,
            })
            .collect();
        self.add_items(file, &items, skip);
    }
}

/// The directory a file's out-of-line child modules live in.
fn module_dir(file: &Path) -> PathBuf {
    let parent = file
        .parent()
        .expect("a source file has a parent")
        .to_path_buf();
    match file.file_name().and_then(|n| n.to_str()) {
        Some("mod.rs") | Some("lib.rs") | Some("main.rs") => parent,
        _ => parent.join(file.file_stem().expect("a .rs file has a stem")),
    }
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).expect("src/ is readable") {
        let p = e.expect("dir entry").path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Every file an out-of-line `#[cfg(test)] mod` declares, by its module name or its `#[path]`.
fn test_only_files(parsed: &[(PathBuf, syn::File)]) -> HashSet<PathBuf> {
    let mut skip = HashSet::new();
    let mut probe = Crate::default();
    for (p, ast) in parsed {
        probe.add_items(p, &ast.items, &mut skip);
    }
    skip
}

fn parse_crate(src: &Path) -> Crate {
    let mut files = Vec::new();
    rust_files(src, &mut files);
    files.sort();
    // Parse everything first so every `#[cfg(test)] mod x;` is known before a file is admitted.
    let parsed: Vec<(PathBuf, syn::File)> = files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("readable source");
            let ast = syn::parse_file(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (p, ast)
        })
        .collect();
    let skip = test_only_files(&parsed);
    let mut krate = Crate::default();
    let mut unused = HashSet::new();
    for (p, ast) in &parsed {
        if !skip.contains(p) {
            krate.add_items(p, &ast.items, &mut unused);
        }
    }
    krate
}

/// Every crate fn name that transitively reaches a seed.
fn blocking_names(krate: &Crate) -> HashSet<String> {
    let mut blocking: HashSet<String> = krate
        .fns
        .iter()
        .filter(|(_, v)| v.iter().any(|f| !f.seeds.is_empty()))
        .map(|(n, _)| n.clone())
        .collect();
    loop {
        let before = blocking.len();
        for (name, v) in &krate.fns {
            if !blocking.contains(name)
                && v.iter()
                    .any(|f| f.calls.iter().any(|c| blocking.contains(c)))
            {
                blocking.insert(name.clone());
            }
        }
        if blocking.len() == before {
            return blocking;
        }
    }
}

/// A shortest call chain from `start` to a seed, for the failure message.
fn chain(krate: &Crate, blocking: &HashSet<String>, start: &str) -> Vec<String> {
    let mut prev: HashMap<String, String> = HashMap::new();
    let mut queue = VecDeque::from([start.to_string()]);
    let mut seen = HashSet::from([start.to_string()]);
    while let Some(n) = queue.pop_front() {
        for f in krate.fns.get(&n).into_iter().flatten() {
            if let Some(seed) = f.seeds.iter().next() {
                let mut path = vec![seed.clone(), n.clone()];
                let mut cur = n.clone();
                while let Some(p) = prev.get(&cur) {
                    path.push(p.clone());
                    cur = p.clone();
                }
                path.reverse();
                return path;
            }
            for c in &f.calls {
                if blocking.contains(c) && seen.insert(c.clone()) {
                    prev.insert(c.clone(), n.clone());
                    queue.push_back(c.clone());
                }
            }
        }
    }
    vec![start.to_string(), "<no chain found>".to_string()]
}

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

/// `(flagged command name → "file: chain")` for the crate at `src`.
fn flagged(krate: &Crate, root: &Path) -> BTreeMap<String, String> {
    let blocking = blocking_names(krate);
    krate
        .commands
        .iter()
        .filter(|c| blocking.contains(&c.name))
        .map(|c| {
            let file = c.file.strip_prefix(root).unwrap_or(&c.file).display();
            let path = chain(krate, &blocking, &c.name).join(" → ");
            (c.name.clone(), format!("{file}: {path}"))
        })
        .collect()
}

/// Ledger entries that no longer flag. A name that is not a sync command never flags, so it is
/// stale by the same rule.
fn stale_entries<'a>(found: &BTreeMap<String, String>, ledger: &[(&'a str, &str)]) -> Vec<&'a str> {
    ledger
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| !found.contains_key(*n))
        .collect()
}

/// Every way `ledger` disagrees with the crate's async commands, one line each. Empty means in
/// step: every async command is listed, and every entry names an async command.
fn async_ledger_problems(krate: &Crate, ledger: &[(&str, &str)]) -> Vec<String> {
    let listed: BTreeSet<&str> = ledger.iter().map(|(n, _)| *n).collect();
    let mut problems: Vec<String> = krate
        .async_commands
        .iter()
        .filter(|a| !listed.contains(a.as_str()))
        .map(|a| format!("  {a} is async but not in ASYNC_COMMANDS (say why its body may block)"))
        .collect();
    for (n, why) in ledger {
        if krate.async_commands.iter().any(|a| a == n) {
            continue;
        }
        let state = if krate.commands.iter().any(|c| c.name == *n) {
            "is SYNC again"
        } else {
            "names no command"
        };
        problems.push(format!("  {n} {state} ({why})"));
    }
    problems
}

#[test]
fn no_sync_tauri_command_reaches_a_blocking_call() {
    let krate = parse_crate(&src_dir());
    let found = flagged(&krate, &src_dir());

    // Anti-vacuity: the enumerator must see every command the source declares. A parser that
    // silently skipped a file would otherwise report "nothing blocks".
    let declared = {
        let mut files = Vec::new();
        rust_files(&src_dir(), &mut files);
        files
            .iter()
            .map(|p| {
                std::fs::read_to_string(p)
                    .expect("readable")
                    .lines()
                    .filter(|l| l.trim_start().starts_with("#[tauri::command"))
                    .count()
            })
            .sum::<usize>()
    };
    let scanned = krate.commands.len() + krate.async_commands.len();
    println!(
        "scanned {scanned} commands ({} sync, {} async); {} crate fns reach a seed",
        krate.commands.len(),
        krate.async_commands.len(),
        blocking_names(&krate).len()
    );
    assert_eq!(
        scanned, declared,
        "the parser saw {scanned} commands but the source declares {declared}; a file or item \
         form is being skipped, so this guard is blind to part of the crate"
    );
    assert!(
        !blocking_names(&krate).is_empty(),
        "no crate fn reaches a seed; the seed list or the call collector is broken"
    );

    let async_problems = async_ledger_problems(&krate, ASYNC_COMMANDS);
    assert!(
        async_problems.is_empty(),
        "ASYNC_COMMANDS is out of step with the source. An async command's body is not scanned, so \
         each one must be listed with its reason; a listed command must stay async (its cost is \
         invisible to the seed scan), and an entry for a deleted command must go:\n{}",
        async_problems.join("\n")
    );

    let ledgered: BTreeSet<&str> = LEDGER.iter().map(|(n, _)| *n).collect();
    let unledgered: Vec<String> = found
        .iter()
        .filter(|(n, _)| !ledgered.contains(n.as_str()))
        .map(|(n, c)| format!("  {n} ({c})"))
        .collect();
    assert!(
        unledgered.is_empty(),
        "these SYNC #[tauri::command]s run on the MAIN THREAD and reach a blocking call. Move \
         the blocking work to a worker (`thread::spawn`, or make the command `async` with \
         `spawn_blocking`); ledger it only if the chain is a false positive:\n{}",
        unledgered.join("\n")
    );

    let command_names: HashSet<&str> = krate.commands.iter().map(|c| c.name.as_str()).collect();
    let stale = stale_entries(&found, LEDGER);
    assert!(
        stale.is_empty(),
        "these LEDGER entries no longer flag (or are not sync commands: {:?}); delete them so \
         the ledger cannot outlive its reason: {stale:?}",
        stale
            .iter()
            .filter(|n| !command_names.contains(**n))
            .collect::<Vec<_>>()
    );
}

// ─── The analyzer's own tests ─────────────────────────────────────────────────────────────────
//
// Each proves one property on a fixture crate small enough to read. These are the paydown WP9
// mutation proofs made permanent: the live test above can only say "today's tree is clean",
// which a broken analyzer would also say.

/// Parse a one-file fixture crate. The directory is returned so it outlives the parse.
fn parse_fixture(src: &str) -> (tempfile::TempDir, Crate) {
    let dir = tempfile::TempDir::new().expect("tempdir");
    std::fs::write(dir.path().join("lib.rs"), src).expect("write fixture");
    let krate = parse_crate(dir.path());
    (dir, krate)
}

/// Parse a one-file fixture crate and return what the guard would flag.
fn flag_fixture(src: &str) -> BTreeMap<String, String> {
    let (dir, krate) = parse_fixture(src);
    flagged(&krate, dir.path())
}

#[test]
fn the_pre_fix_cc_kill_shape_is_flagged_through_three_calls() {
    // The 2026-08-25 P1, reduced: no blocking token in the command body at all.
    let found = flag_fixture(
        r#"
        struct Registry; struct Session;
        impl Registry { fn kill(&mut self) { Session.kill() } }
        impl Session {
            fn kill(&self) { self.poll_reaped(); }
            fn poll_reaped(&self) { std::thread::sleep(std::time::Duration::from_millis(100)); }
        }
        #[tauri::command]
        pub fn cc_kill() { Registry.kill(); }
        "#,
    );
    assert_eq!(
        found
            .get("cc_kill")
            .map(|c| c.ends_with("kill → poll_reaped → sleep")),
        Some(true),
        "got {found:?}"
    );
}

#[test]
fn work_handed_to_a_worker_is_not_flagged_but_the_same_call_inline_is() {
    let spawned = flag_fixture(
        r#"
        fn slow() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn cmd() { std::thread::spawn(move || slow()); }
        "#,
    );
    assert!(spawned.is_empty(), "got {spawned:?}");
    // Positive control: the identical call outside the closure.
    let inline = flag_fixture(
        r#"
        fn slow() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn cmd() { slow(); }
        "#,
    );
    assert!(inline.contains_key("cmd"), "got {inline:?}");
}

#[test]
fn only_a_fully_written_tokio_sleep_is_not_a_thread_sleep() {
    // The shape that forced a workaround in `companion_link::window`: an async pause sharing a fn
    // name (`install`) with something a sync command calls.
    let with = |call: &str| {
        flag_fixture(&format!(
            r#"
            struct Link;
            impl Link {{ async fn install(&self) {{ {call}; }} }}
            #[tauri::command]
            pub fn profile_create() {{ profiles::install(); }}
            "#
        ))
    };
    let tokio = with("tokio::time::sleep(D).await");
    assert!(tokio.is_empty(), "got {tokio:?}");
    for thread_like in [
        "std::thread::sleep(D)",
        "thread::sleep(D)",
        "sleep(D)",
        "time::sleep(D)",
    ] {
        let found = with(thread_like);
        assert!(
            found.contains_key("profile_create"),
            "{thread_like}: {found:?}"
        );
    }
    // Its arguments are still walked: they run where the call is written.
    let arg = with("tokio::time::sleep(std::thread::sleep(D)).await");
    assert!(arg.contains_key("profile_create"), "got {arg:?}");
}

#[test]
fn work_handed_to_on_blocking_worker_is_not_flagged() {
    // The crate's own blocking-pool hop is a boundary like `spawn_blocking`: its closure runs on
    // a worker. (The positive control is the inline call in the test above.)
    let found = flag_fixture(
        r#"
        fn slow() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn cmd() { let _ = crate::blocking::on_blocking_worker("x", move || { slow(); Ok(()) }); }
        "#,
    );
    assert!(found.is_empty(), "got {found:?}");
}

#[test]
fn work_marshalled_to_the_main_thread_is_still_flagged() {
    // A sync command is already ON the main thread, so this freezes the UI just the same. It was
    // a hole while `run_on_main_thread` was treated as a boundary.
    let found = flag_fixture(
        r#"
        #[tauri::command]
        pub fn cmd(app: AppHandle) {
            app.run_on_main_thread(|| std::thread::sleep(std::time::Duration::from_millis(1)));
        }
        "#,
    );
    assert!(found.contains_key("cmd"), "got {found:?}");
}

#[test]
fn async_commands_are_exempt_in_both_spellings() {
    let found = flag_fixture(
        r#"
        fn slow() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub async fn a() { slow(); }
        #[tauri::command(async)]
        pub fn b() { slow(); }
        #[tauri::command]
        pub fn c() { slow(); }
        "#,
    );
    assert_eq!(found.keys().collect::<Vec<_>>(), ["c"], "got {found:?}");
}

#[test]
fn arity_separates_a_thread_join_from_a_path_join() {
    let found = flag_fixture(
        r#"
        #[tauri::command]
        pub fn path_join(p: PathBuf) { let _ = p.join("x"); }
        #[tauri::command]
        pub fn thread_join(h: JoinHandle<()>) { let _ = h.join(); }
        "#,
    );
    assert_eq!(
        found.keys().collect::<Vec<_>>(),
        ["thread_join"],
        "got {found:?}"
    );
}

#[test]
fn a_comment_or_string_naming_a_seed_is_not_a_call() {
    let found = flag_fixture(
        r#"
        /// Calls `std::thread::sleep(d)`, allegedly.
        #[tauri::command]
        pub fn cmd() {
            // std::thread::sleep(std::time::Duration::from_secs(1));
            let _ = "std::thread::sleep(d)";
        }
        "#,
    );
    assert!(found.is_empty(), "got {found:?}");
}

#[test]
fn test_only_code_is_not_part_of_the_graph() {
    // A `#[cfg(test)]` helper named like a production fn must not make the production fn blocking.
    let found = flag_fixture(
        r#"
        fn helper() {}
        #[tauri::command]
        pub fn cmd() { helper(); }
        #[cfg(test)]
        mod tests {
            fn helper() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        }
        "#,
    );
    assert!(found.is_empty(), "got {found:?}");
}

#[test]
fn the_reverse_guard_catches_an_entry_that_no_longer_flags_or_names_nothing() {
    let found = BTreeMap::from([("real".to_string(), "x: real → sleep".to_string())]);
    let ledger = [
        ("real", "kept"),
        ("fixed_since", "stale"),
        ("never_existed", "typo"),
    ];
    assert_eq!(
        stale_entries(&found, &ledger),
        ["fixed_since", "never_existed"]
    );
}

#[test]
fn a_long_chain_is_resolved_to_a_fixpoint_not_a_single_pass() {
    // A single pass over the fn map can still resolve a short chain if iteration happens to
    // visit callees first, and `HashMap` order is random per run. Eight hops make a single-pass
    // closure fail on all but ~1 in 40,320 orders, so this test catches a dropped fixpoint loop.
    let found = flag_fixture(
        r#"
        fn h8() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        fn h7() { h8() } fn h6() { h7() } fn h5() { h6() } fn h4() { h5() }
        fn h3() { h4() } fn h2() { h3() } fn h1() { h2() }
        #[tauri::command]
        pub fn cmd() { h1(); }
        "#,
    );
    assert_eq!(
        found.get("cmd").map(String::as_str),
        Some("lib.rs: cmd → h1 → h2 → h3 → h4 → h5 → h6 → h7 → h8 → sleep"),
        "got {found:?}"
    );
}

#[test]
fn a_cfg_not_test_item_is_production_and_is_scanned() {
    let found = flag_fixture(
        r#"
        #[cfg(not(test))]
        fn helper() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn cmd() { helper(); }
        "#,
    );
    assert!(found.contains_key("cmd"), "got {found:?}");
}

#[test]
fn only_cfg_test_and_cfg_all_test_are_test_only() {
    // `any(test, …)` is compiled outside tests too, so it is production code.
    let any = flag_fixture(
        r#"
        #[cfg(any(test, feature = "probe"))]
        fn helper() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn cmd() { helper(); }
        "#,
    );
    assert!(any.contains_key("cmd"), "got {any:?}");
    let all = flag_fixture(
        r#"
        fn helper() {}
        #[tauri::command]
        pub fn cmd() { helper(); }
        #[cfg(all(test, unix))]
        mod tests {
            fn helper() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        }
        "#,
    );
    assert!(all.is_empty(), "got {all:?}");
}

#[test]
fn a_fn_nested_in_an_impl_method_or_trait_default_body_is_registered() {
    for body in [
        r#"
        struct S;
        impl S { fn run(&self) { fn inner_wait() { std::thread::sleep(std::time::Duration::from_millis(1)); } inner_wait() } }
        #[tauri::command]
        pub fn cmd() { S.run(); }
        "#,
        r#"
        trait T { fn run(&self) { fn inner_wait() { std::thread::sleep(std::time::Duration::from_millis(1)); } inner_wait() } }
        struct S; impl T for S {}
        #[tauri::command]
        pub fn cmd() { S.run(); }
        "#,
    ] {
        let found = flag_fixture(body);
        assert!(found.contains_key("cmd"), "got {found:?} for {body}");
    }
}

#[test]
fn only_closure_and_async_arguments_of_spawn_are_cut() {
    // A crate fn named `spawn` takes a VALUE argument, evaluated on the caller's thread.
    let value_arg = flag_fixture(
        r#"
        struct Helper;
        impl Helper { fn spawn(_: ()) {} }
        fn slow() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn cmd() { Helper::spawn(slow()); }
        "#,
    );
    assert!(value_arg.contains_key("cmd"), "got {value_arg:?}");
    let method_value_arg = flag_fixture(
        r#"
        fn slow() -> u8 { std::thread::sleep(std::time::Duration::from_millis(1)); 0 }
        #[tauri::command]
        pub fn cmd(b: Builder) { b.spawn(slow()); }
        "#,
    );
    assert!(
        method_value_arg.contains_key("cmd"),
        "got {method_value_arg:?}"
    );
    let worker = flag_fixture(
        r#"
        fn slow() { std::thread::sleep(std::time::Duration::from_millis(1)); }
        #[tauri::command]
        pub fn a() { std::thread::spawn(move || slow()); }
        #[tauri::command]
        pub fn b(rt: Runtime) { rt.spawn(async move { slow() }); }
        "#,
    );
    assert!(worker.is_empty(), "got {worker:?}");
}

#[test]
fn an_unlisted_async_command_fails_the_async_ledger() {
    let (_dir, krate) = parse_fixture(
        r#"
        #[tauri::command]
        pub async fn listed() {}
        #[tauri::command(async)]
        pub fn unlisted() {}
        "#,
    );
    let problems = async_ledger_problems(&krate, &[("listed", "why")]);
    assert_eq!(problems.len(), 1, "got {problems:?}");
    assert!(
        problems[0].contains("unlisted is async but not in"),
        "got {problems:?}"
    );
}

#[test]
fn a_listed_command_that_is_sync_or_missing_fails_the_async_ledger() {
    let (_dir, krate) = parse_fixture(
        r#"
        #[tauri::command]
        pub async fn still_async() {}
        #[tauri::command]
        pub fn went_sync() {}
        "#,
    );
    let problems = async_ledger_problems(
        &krate,
        &[("still_async", "a"), ("went_sync", "b"), ("deleted", "c")],
    );
    assert_eq!(problems.len(), 2, "got {problems:?}");
    assert!(
        problems[0].contains("went_sync is SYNC again"),
        "got {problems:?}"
    );
    assert!(
        problems[1].contains("deleted names no command"),
        "got {problems:?}"
    );
}

/// M18 WP7 — the scan never reads a test-only file as production: an out-of-line
/// `#[cfg(test)] #[path = "…"] mod tests;` names its own file. Positive control on the real crate:
/// both `#[path]` test files of `workflow_install` are skipped, and the files that declare them are
/// not (a skip set that grew to swallow production would hide real blocking calls).
#[test]
fn path_named_test_modules_are_not_scanned_as_production() {
    let mut files = Vec::new();
    rust_files(&src_dir(), &mut files);
    let parsed: Vec<(PathBuf, syn::File)> = files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).expect("readable source");
            let ast = syn::parse_file(&text).expect("parses");
            (p, ast)
        })
        .collect();
    let skip = test_only_files(&parsed);
    let wi = src_dir().join("workflow_install");
    for test_file in ["remote_runner_tests.rs", "remote_ops_tests.rs"] {
        assert!(
            skip.contains(&wi.join(test_file)),
            "{test_file} is test-only"
        );
    }
    for production in ["remote_runner.rs", "remote_ops.rs", "commands.rs"] {
        assert!(
            !skip.contains(&wi.join(production)),
            "{production} is production"
        );
    }
}
