//! `winrice` developer CLI (spec 003 §11, ADR 0009). Drives the engine on a
//! test root only: every known folder points under `--root`, the state lives
//! in `--state-dir`, and registry keys must be under `HKCU\Software\WinRice-Test`.
//! Not shipped in the installer.

#[cfg(windows)]
mod crash;
#[cfg(windows)]
mod desired;
mod validate;

use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(name = "winrice", version, about = "WinRice engine developer CLI")]
struct Cli {
    /// WinRice's state folder (database, store, lock). Never the real one.
    /// Required by every command except `validate`.
    #[arg(long)]
    state_dir: Option<PathBuf>,
    /// Test root: {Profile}, {RoamingAppData} and {LocalAppData} point to
    /// Profile, RoamingAppData and LocalAppData under it. Required by every
    /// command except `validate`.
    #[arg(long)]
    root: Option<PathBuf>,
    /// Machine-readable output.
    #[arg(long, global = true)]
    json: bool,
    /// Test builds: abort after the n-th file or registry call.
    #[cfg(feature = "crash-test")]
    #[arg(long)]
    crash_after: Option<u64>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Validate a pack folder offline (spec 004 §11); touches no state.
    Validate {
        pack: PathBuf,
        /// Report only this component (pack-level rules still run).
        #[arg(long)]
        component: Option<String>,
        /// Write each component's canonical outputs here, rendered with the
        /// stand-in root `C:/WinRice/packs/<component>`.
        #[arg(long)]
        emit: Option<PathBuf>,
    },
    /// Plan the change to a desired-state file; prints the plan id and hash.
    Plan { desired: PathBuf },
    /// Apply a plan made by `plan` or `rollback`.
    Apply {
        plan_id: String,
        /// The hash `plan` printed: what runs must be what was shown.
        #[arg(long)]
        hash: String,
    },
    /// Plan a return to restore point SEQ ("pristine": as before WinRice).
    /// Apply the plan with `apply`.
    Rollback { to: String },
    /// Active restore point, drift and "needs repair" details.
    Status,
    /// Restore points, newest first.
    History,
    /// Check the store and the schema.
    Doctor,
    /// Leave "needs repair": run recovery again, or keep things as they are.
    Resolve {
        #[arg(long, conflicts_with = "keep_as_is")]
        retry: bool,
        #[arg(long)]
        keep_as_is: bool,
    },
}

#[cfg(not(windows))]
fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Command::Validate {
        pack,
        component,
        emit,
    } = &cli.command
    {
        return validate::run(pack, component.as_deref(), emit.as_deref(), cli.json);
    }
    eprintln!("winrice: the engine CLI runs on Windows only");
    ExitCode::FAILURE
}

#[cfg(windows)]
fn main() -> ExitCode {
    let cli = Cli::parse();
    if let Command::Validate {
        pack,
        component,
        emit,
    } = &cli.command
    {
        return validate::run(pack, component.as_deref(), emit.as_deref(), cli.json);
    }
    match app::run(&cli) {
        Ok(code) => code,
        Err(e) => {
            if cli.json {
                println!("{}", serde_json::json!({ "error": e }));
            } else {
                eprintln!("winrice: {e}");
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
mod app {
    use super::{Cli, Command};
    use crate::crash::Crashing;
    use crate::desired;
    use serde_json::{Value, json};
    use std::cell::Cell;
    use std::path::{Path, PathBuf};
    use std::process::ExitCode;
    use winrice_core::engine::EngineError;
    use winrice_core::engine::db::{self, Connection};
    use winrice_core::engine::hash::Hash;
    use winrice_core::engine::history::{self, GenInfo};
    use winrice_core::engine::lock::StateLock;
    use winrice_core::engine::observe::{Kept, Sys, capture};
    use winrice_core::engine::plan::{Plan, Snapshot, build};
    use winrice_core::engine::recovery::{self, Recovery};
    use winrice_core::engine::resource::{ResourceKey, ResourceState, Roots};
    use winrice_core::engine::store::BlobStore;
    use winrice_core::engine::txn::{self, GenKind, GenLabel, Outcome, Request};
    use winrice_core::sys::win32::{WinFs, WinRegistry};
    use winrice_core::sys::{SystemClock, fold_case};

    /// Exit codes besides 0 (success) and 1 (error).
    const EXIT_ROLLED_BACK: u8 = 3;
    const EXIT_NEEDS_REPAIR: u8 = 4;

    type Res<T> = Result<T, String>;

    fn err(e: EngineError) -> String {
        e.to_string()
    }

    /// The folder's final path as Windows resolves it (junctions, symbolic
    /// links, 8.3 short names, `\\?\` prefixes), case-folded for comparing.
    /// The folder may not exist yet: its deepest existing ancestor is
    /// resolved and the rest appended, so nothing is created before the
    /// check (review finding 4).
    fn final_path(p: &Path) -> Res<String> {
        let abs = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let mut base = abs.as_path();
        let mut rest = Vec::new();
        let mut full = loop {
            match std::fs::canonicalize(base) {
                Ok(c) => break c,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    let (Some(name), Some(parent)) = (base.file_name(), base.parent()) else {
                        return Err(format!("{}: {e}", p.display()));
                    };
                    rest.push(name.to_owned());
                    base = parent;
                }
                Err(e) => return Err(format!("{}: {e}", base.display())),
            }
        };
        for name in rest.iter().rev() {
            full.push(name);
        }
        let s = full.to_string_lossy();
        let s = if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
            format!(r"\\{unc}")
        } else {
            s.strip_prefix(r"\\?\").unwrap_or(&s).to_owned()
        };
        Ok(fold_case(s.trim_end_matches('\\')))
    }

    /// Whether `path` is `folder` or inside it; both from [`final_path`].
    fn inside(path: &str, folder: &str) -> bool {
        path == folder
            || path
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('\\'))
    }

    /// Refuses test folders that would reach the real profile or WinRice's
    /// real state (spec 003 §11), before anything is created:
    /// - `--root`, its three root folders or `--state-dir` must not be or
    ///   contain the real `USERPROFILE`, `APPDATA` or `LOCALAPPDATA` (they
    ///   may be inside them: temp folders live in `LOCALAPPDATA`);
    /// - none of them may be, contain or be inside the real state folder;
    /// - the root folders and the state folder must not overlap.
    ///
    /// Paths are compared as Windows resolves them, so a junction, another
    /// letter case or a `\\?\` prefix can't get around this.
    fn check_test_paths(root: &Path, state_dir: &Path) -> Res<()> {
        let state = final_path(state_dir)?;
        let roots = ["", "Profile", "RoamingAppData", "LocalAppData"]
            .iter()
            .map(|sub| {
                Ok((
                    format!("--root {}", root.join(sub).display()),
                    final_path(&root.join(sub))?,
                ))
            })
            .collect::<Res<Vec<_>>>()?;
        let mut all = roots.clone();
        all.push((
            format!("--state-dir {}", state_dir.display()),
            state.clone(),
        ));
        for var in ["USERPROFILE", "APPDATA", "LOCALAPPDATA"] {
            let Some(real) = std::env::var_os(var) else {
                continue;
            };
            let real = final_path(Path::new(&real))?;
            for (what, p) in &all {
                if inside(&real, p) {
                    return Err(format!(
                        "{what} is or contains the real {var} folder; use a test folder"
                    ));
                }
            }
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let real_state = final_path(&Path::new(&local).join("io.github.raijumounun.winrice"))?;
            for (what, p) in &all {
                if inside(p, &real_state) || inside(&real_state, p) {
                    return Err(format!("{what} reaches the real WinRice state folder"));
                }
            }
        }
        for (what, p) in roots.iter().skip(1) {
            if inside(p, &state) || inside(&state, p) {
                return Err(format!("{what} and --state-dir overlap"));
            }
        }
        Ok(())
    }

    fn print(json: bool, value: &Value, text: &str) {
        if json {
            println!("{value}");
        } else {
            println!("{text}");
        }
    }

    fn label(kind: GenKind, key: &str, args: Value) -> GenLabel {
        GenLabel {
            kind,
            label_key: key.into(),
            label_args: args.to_string(),
        }
    }

    /// A plan waiting for `apply`, saved in `<state>\plans`.
    #[derive(Debug)]
    struct Saved {
        kind: GenKind,
        target_seq: Option<i64>,
        target: Snapshot,
    }

    fn plans_dir(state: &Path) -> PathBuf {
        state.join("plans")
    }

    /// Saved plans are valid until the next change: a commit deletes them
    /// all, so a stale plan's content can't have been pruned from the store
    /// (review finding 13).
    fn drop_saved_plans(state: &Path) {
        if let Ok(entries) = std::fs::read_dir(plans_dir(state)) {
            for e in entries.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }

    fn save_plan(state: &Path, plan: &Plan, saved: &Saved) -> Res<String> {
        let target: serde_json::Map<String, Value> = saved
            .target
            .iter()
            .map(|(k, s)| (k.as_str().to_owned(), Value::String(s.to_db())))
            .collect();
        let doc = json!({
            "kind": match saved.kind { GenKind::Restore => "restore", _ => "apply" },
            "target_seq": saved.target_seq,
            "hash": plan.hash.to_hex(),
            "target": target,
        });
        // The id covers the target too: two plans with the same steps can
        // still record different managed sets (review finding 13).
        let id = Hash::of(doc.to_string().as_bytes()).to_hex()[..12].to_owned();
        let dir = plans_dir(state);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(format!("{id}.json")), doc.to_string())
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    fn load_plan(state: &Path, id: &str) -> Res<Saved> {
        if id.len() != 12 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("{id:?} is not a plan id"));
        }
        let path = plans_dir(state).join(format!("{id}.json"));
        let text = std::fs::read_to_string(&path).map_err(|_| format!("no saved plan {id}"))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let bad = || format!("saved plan {id} is damaged");
        let kind = match doc["kind"].as_str() {
            Some("restore") => GenKind::Restore,
            Some("apply") => GenKind::Apply,
            _ => return Err(bad()),
        };
        let mut target = Snapshot::new();
        for (k, v) in doc["target"].as_object().ok_or_else(bad)? {
            target.insert(
                ResourceKey::parse(k).map_err(|_| bad())?,
                ResourceState::from_db(v.as_str().ok_or_else(bad)?).ok_or_else(bad)?,
            );
        }
        Ok(Saved {
            kind,
            target_seq: doc["target_seq"].as_i64(),
            target,
        })
    }

    fn describe(plan: &Plan) -> (Value, String) {
        let steps: Vec<Value> = plan
            .steps
            .iter()
            .map(|s| {
                json!({
                    "kind": s.kind.name(),
                    "key": s.key.as_str(),
                    "before": s.before.to_db(),
                    "after": s.after.to_db(),
                })
            })
            .collect();
        let mut text = String::new();
        for (i, s) in plan.steps.iter().enumerate() {
            text.push_str(&format!("  {:>3}. {} {}\n", i + 1, s.kind.name(), s.key));
        }
        if plan.steps.is_empty() {
            text.push_str("  (nothing to do)\n");
        }
        (Value::Array(steps), text)
    }

    fn gen_json(g: &GenInfo, active: Option<i64>) -> Value {
        json!({
            "seq": g.seq,
            "kind": g.kind,
            "label_key": g.label_key,
            "created_at": g.created_at,
            "pinned": g.pinned,
            "active": Some(g.seq) == active,
        })
    }

    pub fn run(cli: &Cli) -> Res<ExitCode> {
        let (Some(root), Some(state)) = (&cli.root, &cli.state_dir) else {
            return Err("--state-dir and --root are required for this command".into());
        };
        check_test_paths(root, state)?;
        std::fs::create_dir_all(state).map_err(|e| format!("{}: {e}", state.display()))?;
        let roots = Roots {
            profile: root.join("Profile"),
            roaming_app_data: root.join("RoamingAppData"),
            local_app_data: root.join("LocalAppData"),
            state: state.clone(),
        };
        for p in [
            &roots.profile,
            &roots.roaming_app_data,
            &roots.local_app_data,
        ] {
            std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
        }

        let (fs, reg, clock) = (WinFs, WinRegistry, SystemClock);
        #[cfg(feature = "crash-test")]
        let left = cli.crash_after;
        #[cfg(not(feature = "crash-test"))]
        let left = None;
        let sys_impl = Crashing {
            fs: &fs,
            reg: &reg,
            left: Cell::new(left),
        };
        let sys = Sys {
            fs: &sys_impl,
            reg: &sys_impl,
            clock: &clock,
            roots: &roots,
        };

        // Start-up, in spec order: lock, database, recovery, drift.
        let _lock = StateLock::acquire(&fs, state).map_err(err)?;
        let mut conn = db::open(&state.join("winrice.db")).map_err(err)?;
        let store = BlobStore::open(&sys_impl, &clock, &state.join("store")).map_err(err)?;
        // "Keep things as they are" accepts the system as it is now, so it
        // doesn't retry the rollback first (review finding 15).
        let keeping = matches!(
            cli.command,
            Command::Resolve {
                keep_as_is: true,
                ..
            }
        );
        let recovered = if keeping {
            recovery::retry_ledger_temps(&conn, sys).map_err(err)?;
            Recovery::Clean
        } else {
            recovery::recover(&mut conn, sys, &store).map_err(err)?
        };
        let blocked = keeping || matches!(recovered, Recovery::NeedsRepair(_));
        let drift = if blocked {
            None
        } else {
            history::check_drift(&mut conn, sys, &store).map_err(err)?
        };
        let start = json!({
            "recovered": match &recovered {
                Recovery::Clean => Value::Null,
                Recovery::RolledBack { txn, drift_seq } => json!({ "txn": txn, "kept_changes": drift_seq }),
                Recovery::NeedsRepair(info) => json!({ "needs_repair": info.txn }),
            },
            "drift_recorded": drift,
        });
        if !cli.json {
            if let Recovery::RolledBack { txn, .. } = &recovered {
                eprintln!("recovered: unfinished transaction {txn} was rolled back");
            }
            if let Some(seq) = drift {
                eprintln!("manual changes found: recorded as restore point {seq}");
            }
        }

        match &cli.command {
            // `main` handles it before the engine starts.
            Command::Validate { .. } => Err("validate needs no engine".into()),
            Command::Plan { desired } => {
                if blocked {
                    return blocked_exit(&conn, cli.json);
                }
                let wanted = desired::load(desired, &store)?;
                let target = history::apply_target(&conn, &wanted).map_err(err)?;
                let (plan, target, kept) = history::plan_to(sys, &store, target).map_err(err)?;
                let id = save_plan(
                    state,
                    &plan,
                    &Saved {
                        kind: GenKind::Apply,
                        target_seq: None,
                        target,
                    },
                )?;
                show_plan(cli.json, &plan, &id, &kept, &start);
                Ok(ExitCode::SUCCESS)
            }
            Command::Rollback { to } => {
                if blocked {
                    return blocked_exit(&conn, cli.json);
                }
                let seq =
                    match to.as_str() {
                        "pristine" => None,
                        n => Some(n.parse::<i64>().map_err(|_| {
                            format!("{n:?}: a restore point number or \"pristine\"")
                        })?),
                    };
                let (plan, target, kept) =
                    history::plan_restore(&conn, sys, &store, seq).map_err(err)?;
                let id = save_plan(
                    state,
                    &plan,
                    &Saved {
                        kind: GenKind::Restore,
                        target_seq: seq,
                        target,
                    },
                )?;
                show_plan(cli.json, &plan, &id, &kept, &start);
                Ok(ExitCode::SUCCESS)
            }
            Command::Apply { plan_id, hash } => {
                if blocked {
                    return blocked_exit(&conn, cli.json);
                }
                let shown = Hash::parse(hash)
                    .ok_or("--hash must be the 64-character hash `plan` printed")?;
                let saved = load_plan(state, plan_id)?;
                // Built again from what is there now: if anything changed since
                // the plan was shown, its hash differs and nothing runs.
                let current = capture(sys, &store, saved.target.keys()).map_err(err)?;
                let plan = build(&current, &saved.target).map_err(|e| e.to_string())?;
                let label = match saved.kind {
                    GenKind::Restore => label(
                        GenKind::Restore,
                        "history.restored",
                        json!({ "seq": saved.target_seq }),
                    ),
                    _ => label(GenKind::Apply, "history.applied", json!({})),
                };
                let outcome = txn::apply(
                    &mut conn,
                    sys,
                    &store,
                    &Request {
                        plan: &plan,
                        shown_hash: &shown,
                        target: &saved.target,
                        label,
                        target_seq: saved.target_seq,
                    },
                );
                let outcome = match outcome {
                    Ok(o) => o,
                    // Failed after the journal was written: the system may be
                    // half-applied until recovery runs (review finding 12).
                    Err(e) if txn::open_transaction(&conn).ok().flatten().is_some() => {
                        print(
                            cli.json,
                            &json!({ "interrupted": e.to_string() }),
                            &format!("interrupted, recovery runs at the next start: {e}"),
                        );
                        return Ok(ExitCode::from(EXIT_NEEDS_REPAIR));
                    }
                    Err(e) => return Err(err(e)),
                };
                let _ = std::fs::remove_file(plans_dir(state).join(format!("{plan_id}.json")));
                match outcome {
                    Outcome::Committed { txn, seq } => {
                        drop_saved_plans(state);
                        // The change is applied; a failed cleanup only warns.
                        let pruned = history::retention(&conn)
                            .and_then(|keep| history::prune(&mut conn, &store, keep));
                        let (pruned_json, warning) = match &pruned {
                            Ok(p) => (json!(p.generations), String::new()),
                            Err(e) => (
                                Value::Null,
                                format!("\nwarning: old restore points not cleaned up: {e}"),
                            ),
                        };
                        print(
                            cli.json,
                            &json!({
                                "committed": { "txn": txn, "seq": seq },
                                "pruned": pruned_json,
                                "prune_error": pruned.as_ref().err().map(ToString::to_string),
                                "start": start,
                            }),
                            &format!(
                                "applied: restore point {seq} ({} steps){warning}",
                                plan.steps.len()
                            ),
                        );
                        Ok(ExitCode::SUCCESS)
                    }
                    Outcome::RolledBack { txn, error } => {
                        print(
                            cli.json,
                            &json!({ "rolled_back": { "txn": txn, "error": error.to_string() } }),
                            &format!("failed and rolled back, nothing changed: {error}"),
                        );
                        Ok(ExitCode::from(EXIT_ROLLED_BACK))
                    }
                    Outcome::NeedsRepair { txn, error } => {
                        print(
                            cli.json,
                            &json!({ "needs_repair": { "txn": txn, "error": error.to_string() } }),
                            &format!(
                                "failed and could not be fully undone (needs repair): {error}"
                            ),
                        );
                        Ok(ExitCode::from(EXIT_NEEDS_REPAIR))
                    }
                }
            }
            Command::Status => {
                let gens = history::generations(&conn).map_err(err)?;
                let active = active_seq(&conn)?;
                let repair = recovery::needs_repair(&conn).map_err(err)?;
                let repair_json = repair.as_ref().map(|r| {
                    json!({ "txn": r.txn, "retries": r.retries,
                            "pending": r.pending.iter().map(|(k, why)| json!({ "key": k, "reason": why })).collect::<Vec<_>>() })
                });
                let mut text = match active {
                    Some(a) => format!("active restore point: {a}"),
                    None => "nothing managed yet".to_owned(),
                };
                text.push_str(&format!("\nrestore points: {}", gens.len()));
                if let Some(r) = &repair {
                    text.push_str(&format!(
                        "\nNEEDS REPAIR (transaction {}, {} failed attempts):",
                        r.txn, r.retries
                    ));
                    for (k, why) in &r.pending {
                        text.push_str(&format!("\n  {k}: {why}"));
                    }
                    text.push_str("\nRun `resolve --retry`, or `resolve --keep-as-is` to accept what is on disk.");
                }
                print(
                    cli.json,
                    &json!({ "active": active, "generations": gens.len(), "needs_repair": repair_json, "start": start }),
                    &text,
                );
                Ok(if repair.is_some() {
                    ExitCode::from(EXIT_NEEDS_REPAIR)
                } else {
                    ExitCode::SUCCESS
                })
            }
            Command::History => {
                let gens = history::generations(&conn).map_err(err)?;
                let active = active_seq(&conn)?;
                let mut text = String::new();
                for g in &gens {
                    let mark = if Some(g.seq) == active { "*" } else { " " };
                    let pin = if g.pinned { " (pinned)" } else { "" };
                    text.push_str(&format!(
                        "{mark} {:>4}  {:<8} {}{pin}\n",
                        g.seq, g.kind, g.label_key
                    ));
                }
                if gens.is_empty() {
                    text.push_str("(no restore points)\n");
                }
                print(
                    cli.json,
                    &Value::Array(gens.iter().map(|g| gen_json(g, active)).collect()),
                    text.trim_end(),
                );
                Ok(ExitCode::SUCCESS)
            }
            Command::Doctor => {
                let schema = db::schema_version(&conn).map_err(err)?;
                let needed = history::referenced_blobs(&conn).map_err(err)?;
                let mut problems = Vec::new();
                for h in &needed {
                    if let Err(e) = store.get(h) {
                        problems.push(format!("{h}: {e}"));
                    }
                }
                let scan = store.scan().map_err(err)?;
                let ok = problems.is_empty();
                let mut text = format!(
                    "schema {}; {} stored files, {} needed, {} stray",
                    schema.unwrap_or(0),
                    scan.blobs.len(),
                    needed.len(),
                    scan.stray.len()
                );
                for p in &problems {
                    text.push_str(&format!("\nPROBLEM {p}"));
                }
                if ok {
                    text.push_str("\nok");
                }
                print(
                    cli.json,
                    &json!({ "schema": schema, "blobs": scan.blobs.len(), "needed": needed.len(),
                             "stray": scan.stray.len(), "problems": problems }),
                    &text,
                );
                Ok(if ok {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                })
            }
            Command::Resolve { retry, keep_as_is } => {
                if !retry && !keep_as_is {
                    return Err("resolve needs --retry or --keep-as-is".into());
                }
                if *retry {
                    // Recovery already ran at start-up; its result is the answer.
                    return match recovered {
                        Recovery::NeedsRepair(info) => {
                            print(
                                cli.json,
                                &json!({ "needs_repair": info.txn, "retries": info.retries }),
                                &format!("still needs repair after {} attempts", info.retries),
                            );
                            Ok(ExitCode::from(EXIT_NEEDS_REPAIR))
                        }
                        _ => {
                            print(
                                cli.json,
                                &json!({ "ok": true, "start": start }),
                                "nothing needs repair",
                            );
                            Ok(ExitCode::SUCCESS)
                        }
                    };
                }
                match recovery::keep_as_is(&mut conn, sys, &store).map_err(err)? {
                    Some(seq) => {
                        print(
                            cli.json,
                            &json!({ "kept_as_is": seq }),
                            &format!("kept things as they are: restore point {seq}"),
                        );
                    }
                    None => print(
                        cli.json,
                        &json!({ "kept_as_is": null }),
                        "nothing needs repair",
                    ),
                }
                Ok(ExitCode::SUCCESS)
            }
        }
    }

    fn active_seq(conn: &Connection) -> Res<Option<i64>> {
        history::active(conn).map_err(err)
    }

    fn show_plan(json: bool, plan: &Plan, id: &str, kept: &[Kept], start: &Value) {
        let (steps, text) = describe(plan);
        let kept_json: Vec<Value> = kept
            .iter()
            .map(|k| json!({ "key": k.key.as_str(), "foreign": k.foreign }))
            .collect();
        let mut kept_text = String::new();
        for k in kept {
            kept_text.push_str(&format!(
                "kept, it holds things WinRice doesn't manage: {} ({})\n",
                k.key,
                k.foreign.join(", ")
            ));
        }
        print(
            json,
            &json!({
                "plan": id,
                "hash": plan.hash.to_hex(),
                "steps": steps,
                "kept": kept_json,
                "start": start,
            }),
            &format!(
                "plan {id} ({} steps):\n{text}{kept_text}apply with:\n  winrice ... apply {id} --hash {}",
                plan.steps.len(),
                plan.hash.to_hex()
            ),
        );
    }

    /// Changes are refused while a transaction needs repair (spec 003 §7).
    fn blocked_exit(conn: &Connection, json: bool) -> Res<ExitCode> {
        let info = recovery::needs_repair(conn).map_err(err)?;
        let txn = info.as_ref().map(|i| i.txn);
        print(
            json,
            &json!({ "needs_repair": txn }),
            "refused: a transaction needs repair; see `status`, then `resolve`",
        );
        Ok(ExitCode::from(EXIT_NEEDS_REPAIR))
    }
}
