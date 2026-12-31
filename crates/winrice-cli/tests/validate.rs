//! `winrice validate` text output (spec 004 §11).

use std::path::PathBuf;
use std::process::Command;

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../winrice-core/tests/fixtures/packs/rules")
        .join(name)
}

fn text(name: &str) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_winrice"))
        .arg("validate")
        .arg(fixture(name))
        .output()
        .expect("runs");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

/// PR 14 review finding 5: the text output lists what consent is for.
#[test]
fn the_text_output_lists_commands_and_widgets_that_lose_something() {
    let (ok, out) = text("l4-033-encoded-powershell");
    assert!(ok, "{out}");
    assert!(
        out.contains("bar (yasb) needs consent: 1 commands"),
        "{out}"
    );
    assert!(
        out.contains("Without commands these lose something: w (callback-neutralized)"),
        "{out}"
    );
    assert!(
        out.contains("cmd-1  high   click-left   w         exec powershell -enc AAAA"),
        "{out}"
    );
    let (ok, out) = text("accept-appearance-only");
    assert!(ok);
    assert!(out.contains("bar (yasb) ok\n"), "{out}");
    assert!(
        !out.contains("lose something") && !out.contains("cmd-"),
        "{out}"
    );
}

/// The plan line and the wallpaper summary (spec 004 §9, §11).
#[test]
fn the_text_output_shows_the_install_plan() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../winrice-core/tests/fixtures/packs/accept/two-components");
    let out = Command::new(env!("CARGO_BIN_EXE_winrice"))
        .arg("validate")
        .arg(&dir)
        .output()
        .expect("runs");
    let shown = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(out.status.success(), "{shown}");
    let size = std::fs::metadata(dir.join("components/walls/one.png"))
        .expect("image")
        .len();
    #[allow(clippy::cast_precision_loss)]
    let kb = format!("{:.1} KB", size as f64 / 1e3);
    assert!(
        shown.contains(&format!("  walls (wallpaper) ok: 1 images, {kb}\n")),
        "{shown}"
    );
    assert!(shown.contains("  bar (yasb) ok\n"), "{shown}");
    assert!(
        shown.contains(
            "Install plan: 2 slots, font JetBrainsMono Nerd Font Propo, YASB 2.0.9\nResult: valid"
        ),
        "{shown}"
    );
    // Rejected components have no plan, so no plan line.
    let (ok, shown) = text("l1-004-dotenv");
    assert!(!ok);
    assert!(!shown.contains("Install plan"), "{shown}");
}

/// `--emit` writes each component's rendered outputs (spec 004 §11).
#[test]
fn emit_writes_the_rendered_outputs() {
    let out = std::env::temp_dir().join(format!("winrice-emit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&out);
    let accept = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../winrice-core/tests/fixtures/packs/accept/accept-css-features");
    let status = Command::new(env!("CARGO_BIN_EXE_winrice"))
        .args(["validate", "--json", "--emit"])
        .arg(&out)
        .arg(&accept)
        .output()
        .expect("runs");
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let read = |n: &str| std::fs::read_to_string(out.join(n)).expect(n);
    let css = read("bar.styles.css");
    assert!(
        css.contains("url(\"C:/WinRice/packs/bar/assets/bg.png\")"),
        "{css}"
    );
    assert!(!css.contains("${"), "{css}");
    let want = std::fs::read_to_string(accept.join("expected/bar.with.config.yaml"))
        .expect("expected file");
    assert_eq!(read("bar.with.config.yaml"), want);
    assert!(out.join("bar.without.config.yaml").is_file());
    // A rejected component has nothing to emit.
    let _ = std::fs::remove_dir_all(&out);
    let rejected = Command::new(env!("CARGO_BIN_EXE_winrice"))
        .args(["validate", "--emit"])
        .arg(&out)
        .arg(fixture("l5-006-http-url"))
        .output()
        .expect("runs");
    assert!(!rejected.status.success());
    assert_eq!(std::fs::read_dir(&out).map(Iterator::count).unwrap_or(0), 0);
    let _ = std::fs::remove_dir_all(&out);
}
