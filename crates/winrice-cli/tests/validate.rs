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
