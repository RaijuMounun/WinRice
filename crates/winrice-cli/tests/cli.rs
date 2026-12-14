//! The developer CLI end to end, as a separate process on the real disk and
//! registry: a temp root, a temp state folder and a test key under
//! `HKCU\Software\WinRice-Test` (spec 003 §9, §11).
#![cfg(windows)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Env {
    dir: tempfile::TempDir,
    reg: String,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let reg = format!("Cli-{name}-{}", std::process::id());
        let env = Self { dir, reg };
        env.reg_delete();
        // The shared parent exists before WinRice first sees it, so no test
        // plans to delete it while another test uses it (review finding 17g).
        let _ = Command::new("reg")
            .args(["add", r"HKCU\Software\WinRice-Test", "/f"])
            .output();
        // The CLI creates the three roots at start; they exist on a real system.
        for root in ["Profile", "LocalAppData", r"RoamingAppData\yasb"] {
            std::fs::create_dir_all(env.root().join(root)).expect("dirs");
        }
        std::fs::write(env.config(), b"original").expect("seed");
        std::fs::write(env.dir.path().join("new.yaml"), b"from the pack").expect("pack file");
        let reg_key = format!(r"HKCU\\Software\\WinRice-Test\\{}", env.reg);
        let desired = format!(
            r#"{{ "resources": [
                {{ "key": "dir:{{RoamingAppData}}\\yasb" }},
                {{ "key": "file:{{RoamingAppData}}\\yasb\\config.yaml", "from": "new.yaml" }},
                {{ "key": "dir:{{RoamingAppData}}\\yasb\\themes" }},
                {{ "key": "regkey:HKCU\\Software\\WinRice-Test" }},
                {{ "key": "regkey:{reg_key}" }},
                {{ "key": "regval:{reg_key}|Mode", "type": "dword", "value": 2 }}
            ] }}"#
        );
        std::fs::write(env.desired(), desired).expect("desired");
        env
    }

    fn root(&self) -> PathBuf {
        self.dir.path().join("root")
    }
    fn state(&self) -> PathBuf {
        self.dir.path().join("state")
    }
    fn desired(&self) -> PathBuf {
        self.dir.path().join("desired.json")
    }
    fn config(&self) -> PathBuf {
        self.root().join(r"RoamingAppData\yasb\config.yaml")
    }

    fn run(&self, args: &[&str]) -> (Output, Value) {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_winrice"));
        cmd.arg("--state-dir")
            .arg(self.state())
            .arg("--root")
            .arg(self.root())
            .arg("--json")
            .args(args);
        let out = cmd.output().expect("runs");
        let json = serde_json::from_slice(&out.stdout).unwrap_or(Value::Null);
        (out, json)
    }

    // Only the crash test uses it; without the feature it would fail `-D warnings`.
    #[cfg(feature = "crash-test")]
    fn reg_key_exists(&self) -> bool {
        Command::new("reg")
            .args([
                "query",
                &format!(r"HKCU\Software\WinRice-Test\{}", self.reg),
            ])
            .output()
            .expect("reg")
            .status
            .success()
    }

    fn reg_value(&self) -> Option<String> {
        let out = Command::new("reg")
            .args([
                "query",
                &format!(r"HKCU\Software\WinRice-Test\{}", self.reg),
                "/v",
                "Mode",
            ])
            .output()
            .expect("reg");
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
    }

    fn reg_delete(&self) {
        let _ = Command::new("reg")
            .args([
                "delete",
                &format!(r"HKCU\Software\WinRice-Test\{}", self.reg),
                "/f",
            ])
            .output();
    }

    /// Plans the desired file and applies it.
    fn plan_and_apply(&self, args: &[&str]) -> (Output, Value) {
        let (out, plan) = self.run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let id = plan["plan"].as_str().expect("plan id").to_owned();
        let hash = plan["hash"].as_str().expect("hash").to_owned();
        self.run(&["apply", &id, "--hash", &hash])
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        self.reg_delete();
    }
}

fn desired_arg(env: &Env) -> String {
    env.desired().to_string_lossy().into_owned()
}

fn tree(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    fn walk(p: &Path, base: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(p).expect("list").flatten() {
            let path = e.path();
            let rel = path
                .strip_prefix(base)
                .expect("under base")
                .display()
                .to_string();
            if path.is_dir() {
                out.push(format!("{rel}\\"));
                walk(&path, base, out);
            } else {
                out.push(format!(
                    "{rel} {}",
                    String::from_utf8_lossy(&std::fs::read(&path).expect("read"))
                ));
            }
        }
    }
    walk(root, root, &mut out);
    out.sort();
    out
}

#[test]
fn plan_apply_drift_rollback_doctor() {
    let env = Env::new("flow");
    let pristine = tree(&env.root());
    let desired = desired_arg(&env);

    let (out, applied) = env.plan_and_apply(&["plan", &desired]);
    assert!(out.status.success(), "{applied}");
    assert_eq!(std::fs::read(env.config()).expect("read"), b"from the pack");
    assert!(env.reg_value().expect("value").contains("0x2"));
    let first = applied["committed"]["seq"].as_i64().expect("seq");

    // A wrong hash runs nothing.
    let (_, plan) = env.run(&["rollback", "pristine"]);
    let id = plan["plan"].as_str().expect("id").to_owned();
    let (out, _) = env.run(&["apply", &id, "--hash", &"0".repeat(64)]);
    assert!(!out.status.success());
    assert_eq!(std::fs::read(env.config()).expect("read"), b"from the pack");

    // A manual edit is noticed at the next start and recorded.
    std::fs::write(env.config(), b"edited by hand").expect("edit");
    let (out, status) = env.run(&["status"]);
    assert!(out.status.success());
    let drift = status["start"]["drift_recorded"]
        .as_i64()
        .expect("drift recorded");
    assert!(drift > first);
    assert_eq!(status["active"].as_i64(), Some(drift));

    // Back to before WinRice: the untouched tree and no registry value.
    let (out, plan) = env.run(&["rollback", "pristine"]);
    assert!(out.status.success());
    let id = plan["plan"].as_str().expect("id").to_owned();
    let hash = plan["hash"].as_str().expect("hash").to_owned();
    let (out, done) = env.run(&["apply", &id, "--hash", &hash]);
    assert!(out.status.success(), "{done}");
    assert_eq!(tree(&env.root()), pristine);
    assert_eq!(env.reg_value(), None);

    // And forward again to the manually edited point.
    let (out, plan) = env.run(&["rollback", &drift.to_string()]);
    assert!(out.status.success());
    let id = plan["plan"].as_str().expect("id").to_owned();
    let hash = plan["hash"].as_str().expect("hash").to_owned();
    let (out, _) = env.run(&["apply", &id, "--hash", &hash]);
    assert!(out.status.success());
    assert_eq!(
        std::fs::read(env.config()).expect("read"),
        b"edited by hand"
    );

    let (out, history) = env.run(&["history"]);
    assert!(out.status.success());
    assert!(history.as_array().expect("list").len() >= 4);
    let (out, doctor) = env.run(&["doctor"]);
    assert!(out.status.success(), "{doctor}");
    assert_eq!(doctor["problems"].as_array().map(Vec::len), Some(0));
}

#[test]
fn refuses_the_real_profile_and_other_registry_keys() {
    let env = Env::new("guard");
    let profile = std::env::var("USERPROFILE").expect("USERPROFILE");
    let out = Command::new(env!("CARGO_BIN_EXE_winrice"))
        .args(["--state-dir"])
        .arg(env.state())
        .args(["--root", &profile, "status"])
        .output()
        .expect("runs");
    assert!(!out.status.success());

    std::fs::write(
        env.desired(),
        r#"{ "resources": [ { "key": "regkey:HKCU\\Software\\Microsoft\\X" } ] }"#,
    )
    .expect("desired");
    let (out, _) = env.run(&["plan", &desired_arg(&env)]);
    assert!(!out.status.success(), "only the test key is allowed");

    // WinRice's own database and store can't be managed (review finding 3).
    for key in [r"file:{State}\\winrice.db", r"dir:{State}\\store"] {
        std::fs::write(
            env.desired(),
            format!(r#"{{ "resources": [ {{ "key": "{key}", "absent": true }} ] }}"#),
        )
        .expect("desired");
        let (out, _) = env.run(&["plan", &desired_arg(&env)]);
        assert!(!out.status.success(), "{key} must be refused");
    }
    let (out, doctor) = env.run(&["doctor"]);
    assert!(out.status.success(), "{doctor}");
}

/// `--crash-after n` kills the process at every call of an apply in turn; the
/// next start recovers to exactly the start (spec 003 §11, §12).
#[cfg(feature = "crash-test")]
#[test]
fn a_killed_apply_is_recovered_at_the_next_start() {
    // What a finished apply leaves, to compare a crash after the commit with.
    let applied = {
        let env = Env::new("crash-ref");
        let (out, _) = env.plan_and_apply(&["plan", &desired_arg(&env)]);
        assert!(out.status.success());
        tree(&env.root())
    };
    let mut rollbacks = 0;
    for n in 1.. {
        let env = Env::new(&format!("crash{n}"));
        let pristine = tree(&env.root());
        let (out, plan) = env.run(&["plan", &desired_arg(&env)]);
        assert!(out.status.success());
        let id = plan["plan"].as_str().expect("id").to_owned();
        let hash = plan["hash"].as_str().expect("hash").to_owned();
        let (out, _) = env.run(&[
            "--crash-after",
            &n.to_string(),
            "apply",
            &id,
            "--hash",
            &hash,
        ]);
        if out.status.success() {
            break; // the apply finished in fewer calls than n
        }
        let (out, status) = if n % 10 == 0 {
            // Recovery itself is killed at every call in turn, until a start
            // gets through (review finding 17h).
            let mut m = 1;
            loop {
                let run = env.run(&["--crash-after", &m.to_string(), "status"]);
                if run.0.status.success() {
                    break run;
                }
                m += 1;
            }
        } else {
            env.run(&["status"])
        };
        assert!(out.status.success(), "{status}");
        let t = tree(&env.root());
        if status["start"]["recovered"]["txn"].is_i64() {
            rollbacks += 1;
            assert_eq!(t, pristine, "crash after {n}");
            assert!(
                !env.reg_key_exists(),
                "crash after {n}: the key is gone too"
            );
        } else if t == pristine {
            // Killed before the journal was written: nothing happened.
            assert!(!env.reg_key_exists(), "crash after {n}");
        } else {
            // Killed after the commit: exactly the target (review finding 17f).
            assert_eq!(t, applied, "crash after {n}: {status}");
            assert!(
                env.reg_value().is_some_and(|v| v.contains("0x2")),
                "crash after {n}"
            );
        }
    }
    assert!(
        rollbacks >= 10,
        "the crash points must hit the middle of the apply"
    );
}

/// Review finding 4 (2026-12-08): the guard compares paths as Windows
/// resolves them. The child process gets fake profile folders, so a guard
/// that lets something through still touches nothing real.
#[test]
fn the_guard_sees_through_case_prefixes_and_junctions() {
    let dir = tempfile::tempdir().expect("temp dir");
    let fake = |name: &str| {
        let p = dir.path().join(name);
        std::fs::create_dir_all(&p).expect("dir");
        p
    };
    let (profile, roaming, local) = (fake("profile"), fake(r"profile\roaming"), fake("local"));
    let real_state = local.join("io.github.raijumounun.winrice");
    let run = |root: &Path, state: &Path| {
        Command::new(env!("CARGO_BIN_EXE_winrice"))
            .env("USERPROFILE", &profile)
            .env("APPDATA", &roaming)
            .env("LOCALAPPDATA", &local)
            .arg("--state-dir")
            .arg(state)
            .arg("--root")
            .arg(root)
            .arg("status")
            .output()
            .expect("runs")
    };
    let root = dir.path().join("root");
    let state = dir.path().join("state");

    let upper = PathBuf::from(real_state.to_string_lossy().replace(
        "io.github.raijumounun.winrice",
        "IO.GITHUB.RAIJUMOUNUN.WINRICE",
    ));
    let verbatim = PathBuf::from(format!(r"\?\{}", real_state.display()));
    for bad_state in [&real_state, &upper, &verbatim, &real_state.join("sub")] {
        let out = run(&root, bad_state);
        assert!(
            !out.status.success(),
            "{} must be refused",
            bad_state.display()
        );
    }
    assert!(!real_state.exists(), "nothing was created before the check");

    // A root folder that is a junction to the real profile.
    let linked = dir.path().join("linked");
    std::fs::create_dir(&linked).expect("dir");
    let mk = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(linked.join("Profile"))
        .arg(&profile)
        .output()
        .expect("mklink");
    assert!(mk.status.success(), "mklink /J failed");
    assert!(
        !run(&linked, &state).status.success(),
        "junction to the profile"
    );
    std::fs::remove_dir(linked.join("Profile")).expect("remove junction");

    // Root folders and the state folder overlap.
    assert!(!run(&root, &root.join("Profile")).status.success());
    assert!(!run(&state.join("x"), &state).status.success());

    // Separate test folders are fine.
    let out = run(&root, &state);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Review finding 13 (2026-12-08): a plan's id covers its target, and a
/// commit makes every other saved plan stale.
#[test]
fn plan_ids_cover_the_target_and_a_commit_drops_other_plans() {
    let env = Env::new("plans");
    let write = |name: &str, extra: &str| {
        let p = env.dir.path().join(name);
        std::fs::write(
            &p,
            format!(
                r#"{{ "resources": [
                    {{ "key": "file:{{RoamingAppData}}\\yasb\\config.yaml", "from": "new.yaml" }}{extra}
                ] }}"#
            ),
        )
        .expect("desired");
        p.to_string_lossy().into_owned()
    };
    // The same single step; the second also lists a folder that is already there.
    let a = write("a.json", "");
    let b = write("b.json", r#", { "key": "dir:{RoamingAppData}\\yasb" }"#);
    let (out, plan_a) = env.run(&["plan", &a]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (out, plan_b) = env.run(&["plan", &b]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(plan_a["hash"], plan_b["hash"], "same steps");
    assert_ne!(plan_a["plan"], plan_b["plan"], "different targets");

    let (out, _) = env.run(&[
        "apply",
        plan_a["plan"].as_str().expect("id"),
        "--hash",
        plan_a["hash"].as_str().expect("hash"),
    ]);
    assert!(out.status.success());
    let (out, _) = env.run(&[
        "apply",
        plan_b["plan"].as_str().expect("id"),
        "--hash",
        plan_b["hash"].as_str().expect("hash"),
    ]);
    assert!(!out.status.success(), "stale after the commit");
}
