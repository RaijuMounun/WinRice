use super::*;
use crate::pack::tree::{Entry, EntryKind};
use crate::pack::yaml::read;

fn file(path: &str) -> Entry {
    Entry {
        path: path.to_owned(),
        kind: EntryKind::File,
        bytes: Vec::new(),
    }
}

/// `bar` (yasb) and `walls` (wallpaper), with a few files.
fn tree() -> PackTree {
    PackTree {
        entries: [
            "components/bar/assets/walls/a.png",
            "components/bar/assets/icon.png",
            "components/bar/scripts/a.ps1",
            "components/bar/scripts/b.CMD",
            "components/bar/scripts/notes.txt",
            "components/bar/scripts/sub/c.ps1",
            "components/bar/other/x.png",
            "components/walls/one.png",
        ]
        .into_iter()
        .map(file)
        .collect(),
    }
}

fn with<T>(f: impl FnOnce(&Pack<'_>) -> T) -> T {
    let m = crate::pack::tests::manifest();
    let t = tree();
    let pack = Pack {
        tree: &t,
        manifest: &m,
        me: &m.components[0],
    };
    f(&pack)
}

fn res(value: &str, want: Want) -> Result<(String, Option<String>), &'static str> {
    with(|p| resolve(value, want, p))
}

#[test]
fn placeholders_resolve_inside_assets_or_a_wallpaper_component() {
    assert_eq!(
        res("${COMPONENT}/assets/walls", Want::Folder),
        Ok(("components/bar/assets/walls".to_owned(), None))
    );
    assert_eq!(
        res("${COMPONENT}/assets", Want::Folder),
        Ok(("components/bar/assets".to_owned(), None))
    );
    assert_eq!(
        res("${COMPONENT:walls}", Want::Folder),
        Ok(("components/walls".to_owned(), Some("walls".to_owned())))
    );
    assert_eq!(
        res("${COMPONENT:walls}/one.png", Want::File),
        Ok((
            "components/walls/one.png".to_owned(),
            Some("walls".to_owned())
        ))
    );
    assert_eq!(
        res("${COMPONENT:bar}/assets/icon.png", Want::File),
        Ok(("components/bar/assets/icon.png".to_owned(), None)),
        "naming itself is no reference"
    );
    for (value, want, why) in [
        ("C:/walls", Want::Folder, "not_a_placeholder"),
        ("x${COMPONENT}/assets", Want::Folder, "not_a_placeholder"),
        ("${COMPONENTS}/assets", Want::Folder, "not_a_placeholder"),
        ("${COMPONENT:walls", Want::Folder, "not_a_placeholder"),
        ("${COMPONENT:nope}", Want::Folder, "unknown_component"),
        ("${COMPONENT}assets", Want::Folder, "bad_path"),
        ("${COMPONENT}/", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets//walls", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets/../other", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets/./walls", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets\\walls", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets/%TEMP%", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets/~", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets/c:", Want::Folder, "bad_path"),
        ("${COMPONENT}/assets/a\nb", Want::Folder, "bad_path"),
        ("${COMPONENT}", Want::Folder, "outside"),
        ("${COMPONENT}/other", Want::Folder, "outside"),
        ("${COMPONENT}/scripts", Want::Folder, "outside"),
        ("${COMPONENT}/assets/none", Want::Folder, "missing"),
        ("${COMPONENT}/assets/icon.png", Want::Folder, "missing"),
        ("${COMPONENT}/assets/walls", Want::File, "missing"),
        ("${COMPONENT:walls}/two.png", Want::File, "missing"),
    ] {
        assert_eq!(res(value, want), Err(why), "{value}");
    }
}

#[test]
fn scripts_are_this_component_s_and_flat() {
    assert_eq!(
        res("${COMPONENT}/scripts/a.ps1", Want::Script),
        Ok(("components/bar/scripts/a.ps1".to_owned(), None))
    );
    for (value, why) in [
        ("${COMPONENT:walls}/one.png", "outside"),
        ("${COMPONENT}/scripts", "outside"),
        ("${COMPONENT}/scripts/sub/c.ps1", "outside"),
        ("${COMPONENT}/assets/icon.png", "outside"),
        ("${COMPONENT}/scripts/gone.ps1", "missing"),
    ] {
        assert_eq!(res(value, Want::Script), Err(why), "{value}");
    }
}

fn found(src: &str, commands: &[&str]) -> Found {
    let root = read(src.as_bytes()).expect("yaml");
    let commands = commands.iter().map(|s| (*s).to_owned()).collect();
    with(|p| check(&root, p, &commands))
}

fn hits(f: &Found) -> Vec<String> {
    f.hits
        .iter()
        .map(|h| format!("{} {} {}", h.rule, h.path, h.args[0].1))
        .collect()
}

const CB: &str = "widgets.w.options.callbacks.on_left";

fn clock(on_left: &str) -> String {
    format!(
        "widgets:\n  w:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      callbacks:\n        on_left: '{on_left}'\n"
    )
}

#[test]
fn commands_may_start_a_token_with_a_script() {
    let f = found(
        &clock(r#"exec cmd /c "${COMPONENT}/scripts/a.ps1" ${COMPONENT}/scripts/b.CMD"#),
        &[CB],
    );
    assert!(f.hits.is_empty(), "{:?}", hits(&f));
    assert_eq!(f.unused, Vec::<String>::new());
    let f = found(&clock("exec x\t${COMPONENT}/scripts/a.ps1"), &[CB]);
    assert!(f.hits.is_empty(), "a tab ends a token too");
    let f = found(
        &clock("exec x=${COMPONENT}/scripts/a.ps1 ${COMPONENT}/scripts/gone.ps1"),
        &[CB],
    );
    assert_eq!(
        hits(&f),
        [
            format!("L4-026 {CB} inside_a_token"),
            format!("L4-026 {CB} missing")
        ]
    );
    // Not a command: refused wherever it is.
    let f = found(&clock("exec ${COMPONENT}/scripts/a.ps1"), &[]);
    assert_eq!(hits(&f), [format!("L4-026 {CB} not_allowed_here")]);
}

#[test]
fn unused_scripts_are_the_flat_script_files_nothing_names() {
    let f = found(&clock("toggle_label"), &[]);
    assert_eq!(f.unused, ["scripts/a.ps1", "scripts/b.CMD"]);
    let f = found(&clock("exec ${COMPONENT}/scripts/a.ps1"), &[CB]);
    assert_eq!(f.unused, ["scripts/b.CMD"]);
}

#[test]
fn image_paths_and_icons_are_always_checked() {
    let src = "widgets:\n  w:\n    type: \"yasb.wallpapers.WallpapersWidget\"\n    options:\n      image_path: [\"${COMPONENT}/assets/walls\", \"${COMPONENT:walls}\", \"walls\"]\n  a:\n    type: \"yasb.applications.ApplicationsWidget\"\n    options:\n      app_list:\n        - {icon: \"${COMPONENT}/assets/icon.png\", launch: \"x\"}\n        - {icon: \"C:/i.png\", launch: \"x\"}\n  c:\n    type: \"yasb.clock.ClockWidget\"\n    options:\n      image_path: \"${COMPONENT}/assets/walls\"\n";
    let f = found(src, &[]);
    assert_eq!(
        hits(&f),
        [
            "L4-025 widgets.w.options.image_path[2] not_a_placeholder",
            "L4-025 widgets.a.options.app_list[1].icon not_a_placeholder",
            "L4-026 widgets.c.options.image_path not_allowed_here",
        ]
    );
    assert_eq!(
        f.refs,
        [Ref {
            id: "walls".to_owned(),
            line: 5,
            column: 49,
            path: "widgets.w.options.image_path[1]".to_owned()
        }]
    );
    let single = "widgets:\n  w:\n    type: \"yasb.wallpapers.WallpapersWidget\"\n    options:\n      image_path: \"C:/w\"\n";
    assert_eq!(
        hits(&found(single, &[])),
        ["L4-025 widgets.w.options.image_path not_a_placeholder"]
    );
}

#[test]
fn a_placeholder_anywhere_else_is_refused() {
    let src = "bars:\n  main:\n    class_name: \"${COMPONENT}\"\nkomorebi:\n  start_command: \"${COMPONENT:walls}\"\n";
    assert_eq!(
        hits(&found(src, &[])),
        [
            "L4-026 bars.main.class_name not_allowed_here",
            "L4-026 komorebi.start_command not_allowed_here"
        ]
    );
    // A command must still name its own scripts.
    assert_eq!(
        hits(&found(src, &["komorebi.start_command"])),
        [
            "L4-026 bars.main.class_name not_allowed_here",
            "L4-026 komorebi.start_command outside"
        ]
    );
    assert!(found("widgets: 5\n", &[]).hits.is_empty());
}

/// PR 22 review finding 1: a key is never a checked place, so a
/// placeholder in one is refused rather than rendered.
#[test]
fn a_placeholder_in_a_key_is_refused() {
    let src = "widgets:\n  w:\n    options:\n      icons:\n        \"${COMPONENT:nope}\": \"a\"\n        \"x${COMPONENT}\": \"b\"\n";
    assert_eq!(
        hits(&found(src, &[])),
        [
            "L4-026 widgets.w.options.icons.${COMPONENT:nope} not_allowed_here",
            "L4-026 widgets.w.options.icons.x${COMPONENT} not_allowed_here"
        ]
    );
}
