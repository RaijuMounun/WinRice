//! `winrice validate <pack dir>` (spec 004 §11): reads the folder, runs the
//! validator, prints the report. Touches no state; runs on any platform.

use serde_json::json;
use std::path::Path;
use std::process::ExitCode;
use winrice_core::pack::{self, Context, Entry, EntryKind, PackTree, PackVerdict, Report, Verdict};

pub fn run(dir: &Path, component: Option<&str>, emit: Option<&Path>, json: bool) -> ExitCode {
    let tree = match read_tree(dir) {
        Ok(t) => t,
        Err(e) => {
            if json {
                println!("{}", json!({ "format_version": 1, "error": e }));
            } else {
                eprintln!("winrice: {e}");
            }
            return ExitCode::FAILURE;
        }
    };
    let mut report = pack::validate(&tree, &Context::current());
    if let Some(id) = component {
        if report.pack == PackVerdict::Ok && !report.components.iter().any(|c| c.id == id) {
            let e = format!("no component `{id}` in this pack");
            if json {
                println!("{}", json!({ "format_version": 1, "error": e }));
            } else {
                eprintln!("winrice: {e}");
            }
            return ExitCode::FAILURE;
        }
        report.components.retain(|c| c.id == id);
        report
            .findings
            .retain(|f| f.component.is_none() || f.component.as_deref() == Some(id));
    }
    if json {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
    } else {
        print_text(dir, &report);
    }
    if let Some(out) = emit
        && let Err(e) = write_outputs(out, &report)
    {
        eprintln!("winrice: --emit: {e}");
        return ExitCode::FAILURE;
    }
    if valid(&report) {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `--emit` (spec 004 §11): each listed component's outputs, rendered with
/// the stand-in root, as `<id>.with.config.yaml`, `<id>.without.config.yaml`
/// and `<id>.styles.css`. A rejected component has none.
fn write_outputs(dir: &Path, report: &Report) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let folder = |id: &str| Some(pack::stand_in(id));
    for c in &report.components {
        let Some(o) = &c.outputs else { continue };
        let r = pack::render(o, &c.id, &folder).map_err(|e| format!("{}: {e}", c.id))?;
        let files = [
            ("with.config.yaml", Some(&r.config_with)),
            ("without.config.yaml", Some(&r.config_without)),
            ("styles.css", r.styles.as_ref()),
        ];
        for (name, text) in files {
            if let Some(t) = text {
                let path = dir.join(format!("{}.{name}", c.id));
                std::fs::write(&path, t).map_err(|e| format!("{}: {e}", path.display()))?;
            }
        }
    }
    Ok(())
}

/// Exit 0 only when the pack and every component can be installed.
fn valid(r: &Report) -> bool {
    r.pack == PackVerdict::Ok && r.components.iter().all(|c| c.verdict != Verdict::Rejected)
}

fn print_text(dir: &Path, r: &Report) {
    let name = r.name.as_deref().unwrap_or("(unreadable manifest)");
    let version = r.version.as_deref().unwrap_or("");
    println!("Pack: {name} {version} (local: {})", dir.display());
    if !r.collection.is_empty() {
        println!("  A collection: pick one of {}", r.collection.join(", "));
    }
    for f in r.findings_of(None) {
        println!("  {}", line(f));
    }
    for c in &r.components {
        let verdict = match c.verdict {
            Verdict::Ok => "ok",
            Verdict::Consent => "needs consent",
            Verdict::ConsentOnly => "installs only with its commands",
            Verdict::Rejected => "rejected",
        };
        if c.commands.is_empty() {
            println!("  {} ({}) {verdict}", c.id, c.slot);
        } else {
            println!(
                "  {} ({}) {verdict}: {} commands",
                c.id,
                c.slot,
                c.commands.len()
            );
        }
        if let Some(l) = losing_line(c) {
            println!("    {l}");
        }
        for cmd in &c.commands {
            println!("    {}", command_line(cmd));
        }
        for f in r.findings_of(Some(&c.id)) {
            println!("    {}", line(f));
        }
    }
    println!("Result: {}", if valid(r) { "valid" } else { "rejected" });
}

/// `Without commands these lose something: …` (spec 004 §11).
fn losing_line(c: &pack::ComponentReport) -> Option<String> {
    if c.widgets_losing.is_empty() {
        return None;
    }
    let names: Vec<String> = c
        .widgets_losing
        .iter()
        .map(|l| {
            let effects: Vec<String> = l
                .effects
                .iter()
                .filter_map(|e| serde_json::to_value(e).ok())
                .filter_map(|v| v.as_str().map(String::from))
                .collect();
            format!("{} ({})", l.widget, effects.join(", "))
        })
        .collect();
    Some(format!(
        "Without commands these lose something: {}",
        names.join(", ")
    ))
}

/// One command-list row: id, risk, trigger, widget, raw command.
fn command_line(c: &pack::Command) -> String {
    let risk = match c.risk {
        pack::Risk::High => "high",
        pack::Risk::Normal => "normal",
    };
    let widget = c.widget.as_deref().unwrap_or("-");
    format!(
        "{:<6} {risk:<6} {:<12} {widget:<9} {}",
        c.id, c.trigger, c.raw
    )
}

fn line(f: &pack::Finding) -> String {
    let severity = serde_json::to_value(f.severity)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    let mut at = f
        .file
        .clone()
        .or_else(|| f.path.clone())
        .unwrap_or_default();
    if let Some(l) = f.line {
        at.push_str(&format!(":{l}"));
    }
    let args: Vec<String> = f.args.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{severity} {} {at} {}", f.rule, args.join(" "))
        .trim_end()
        .to_owned()
}

/// Reads the pack folder. Links (symlinks, junctions, any reparse point) are
/// reported as links, never followed (spec 004 §11, L1-001).
fn read_tree(root: &Path) -> Result<PackTree, String> {
    let meta = std::fs::symlink_metadata(root).map_err(|e| format!("{}: {e}", root.display()))?;
    if !meta.is_dir() || is_link(&meta) {
        return Err(format!("{}: not a folder", root.display()));
    }
    let mut entries = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let list = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for item in list {
            let p = item.map_err(|e| format!("{}: {e}", dir.display()))?.path();
            let rel = p
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let m = std::fs::symlink_metadata(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            if is_link(&m) {
                entries.push(Entry {
                    path: rel,
                    kind: EntryKind::Link,
                    bytes: Vec::new(),
                });
            } else if m.is_dir() {
                entries.push(Entry {
                    path: rel,
                    kind: EntryKind::Dir,
                    bytes: Vec::new(),
                });
                stack.push(p);
            } else {
                // Files outside `preview/` and `components/` are ignored (L1-012):
                // listed, never read. Others are read up to one byte past the
                // largest file limit, so a huge file is an L1-007, not a huge read.
                let laid_out = rel.starts_with("preview/") || rel.starts_with("components/");
                let bytes = if laid_out || !rel.contains('/') {
                    read_capped(&p).map_err(|e| format!("{}: {e}", p.display()))?
                } else {
                    Vec::new()
                };
                entries.push(Entry {
                    path: rel,
                    kind: EntryKind::File,
                    bytes,
                });
            }
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(PackTree { entries })
}

#[cfg(windows)]
fn is_link(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    m.file_type().is_symlink() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

#[cfg(not(windows))]
fn is_link(m: &std::fs::Metadata) -> bool {
    m.file_type().is_symlink()
}

fn read_capped(p: &Path) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let cap = u64::try_from(pack::MAX_FILE_BYTES).unwrap_or(u64::MAX) + 1;
    let mut bytes = Vec::new();
    std::fs::File::open(p)?.take(cap).read_to_end(&mut bytes)?;
    Ok(bytes)
}
