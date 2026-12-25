use super::*;
use crate::pack::yaml::read;

fn tree(src: &str) -> Node {
    read(src.as_bytes()).expect("yaml")
}

fn run(src: &str) -> Found {
    let mut found = Found::default();
    check(&tree(src), &mut found);
    found
}

fn rules(f: &Found) -> Vec<String> {
    f.hits
        .iter()
        .map(|h| format!("{} {}", h.rule, h.path))
        .collect()
}

/// The without-commands output of `src`, as canonical JSON.
fn stripped(src: &str) -> String {
    let mut t = tree(src);
    strip(&mut t);
    canonical(&t)
}

fn same(a: &str, b: &str) {
    assert_eq!(stripped(a), canonical(&tree(b)));
}

/// One widget `w` of type `ty` with these option lines (6-space indent).
fn one(ty: &str, opts: &str) -> String {
    format!("widgets:\n  w:\n    type: \"{ty}\"\n    options:\n{opts}")
}

#[test]
fn every_default_deny_type_is_removed_with_its_entry() {
    for (ty, kind, trigger) in DENY {
        let f = run(&one(ty, "      label: \"x\"\n"));
        assert_eq!(rules(&f), ["L4-020 widgets.w"], "{ty}");
        let d = &f.commands[0];
        assert_eq!((d.kind, d.trigger.as_str()), (kind, trigger), "{ty}");
        assert_eq!(d.effect, Effect::WidgetRemoved);
        assert_eq!(d.raw, ty);
        assert_eq!(d.widget, Some(("w".to_owned(), ty.to_owned())));
        assert!(
            d.extra
                .as_deref()
                .is_some_and(|e| e.contains("\"label\":\"x\""))
        );
    }
    assert!(
        run(&one("yasb.clock.ClockWidget", "      label: \"x\"\n"))
            .commands
            .is_empty()
    );
}

#[test]
fn a_custom_widget_shows_its_command_and_when_it_runs() {
    let ty = CUSTOM;
    let f = run(&one(
        ty,
        "      exec_options:\n        run_cmd: \"whoami\"\n",
    ));
    let d = &f.commands[0];
    assert_eq!(d.raw, "whoami");
    assert_eq!(d.path, "widgets.w.options.exec_options.run_cmd");
    assert_eq!((d.line, d.column), (6, 18));
    assert_eq!(d.trigger, "timer 120000", "YASB's default interval");
    let f = run(&one(
        ty,
        "      exec_options:\n        run_cmd: \"whoami\"\n        run_interval: 5\n",
    ));
    assert_eq!(f.commands[0].trigger, "timer 5");
    let f = run(&one(
        ty,
        "      exec_options:\n        run_cmd: \"whoami\"\n        run_once: true\n        run_interval: 5\n",
    ));
    assert_eq!(f.commands[0].trigger, "startup");
    let f = run(&one(
        ty,
        "      exec_options:\n        run_cmd: \"whoami\"\n        run_once: false\n",
    ));
    assert_eq!(f.commands[0].trigger, "timer 120000");
    // No command: the entry names the widget.
    let f = run(&one(ty, "      exec_options:\n        run_cmd: null\n"));
    assert_eq!(
        (f.commands[0].raw.as_str(), f.commands[0].path.as_str()),
        (ty, "widgets.w")
    );
    assert_eq!(f.commands[0].trigger, "startup");
}

#[test]
fn the_digest_part_of_a_removed_widget_is_its_whole_sorted_entry() {
    let a = run(&one(
        "yasb.github.GithubWidget",
        "      b: 1\n      a: [true, null, 1.5, \"s\"]\n",
    ));
    assert_eq!(
        a.commands[0].extra.as_deref(),
        Some(r#"{"options":{"a":[true,null,1.5,"s"],"b":1},"type":"yasb.github.GithubWidget"}"#)
    );
}

#[test]
fn a_removed_widget_takes_every_reference_with_it() {
    let src = "bars:\n  main:\n    style_adaptive_exclude: [\"c\", \"k\"]\n    widgets:\n      left: [\"c\", \"k\"]\n      center: [\"c\"]\n      right: [\"g\", \"c\"]\n  other: {}\nwidgets:\n  c:\n    type: \"yasb.obs.ObsWidget\"\n  k:\n    type: \"yasb.clock.ClockWidget\"\n  g:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [\"c\"]\n      collapse_options:\n        exclude_widgets: [\"c\", \"k\"]\n";
    let want = "bars:\n  main:\n    style_adaptive_exclude: [\"k\"]\n    widgets:\n      left: [\"k\"]\n      center: []\n      right: [\"g\"]\n  other: {}\nwidgets:\n  k:\n    type: \"yasb.clock.ClockWidget\"\n  g:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: []\n      collapse_options:\n        exclude_widgets: [\"k\"]\n";
    same(src, want);
    // Nothing removed: references to a missing name are left alone.
    let keep = "bars:\n  main:\n    widgets:\n      left: [\"gone\"]\nwidgets:\n  k:\n    type: \"yasb.clock.ClockWidget\"\n";
    same(keep, keep);
}

#[test]
fn command_items_are_listed_and_stripped() {
    let src = one(
        WALLPAPERS,
        "      image_path: \"x\"\n      run_after: [\"a\", \"\", \"b\"]\n",
    );
    let f = run(&src);
    assert_eq!(
        rules(&f),
        [
            "L4-021 widgets.w.options.run_after[0]",
            "L4-021 widgets.w.options.run_after[2]"
        ]
    );
    assert!(f.commands.iter().all(|d| d.trigger == "wallpaper-change"
        && d.kind == Kind::Command
        && d.effect == Effect::ItemRemoved));
    same(
        &src,
        &one(
            WALLPAPERS,
            "      image_path: \"x\"\n      run_after: [\"\"]\n",
        ),
    );

    let menu = one(
        HOME,
        "      power_menu: false\n      menu_list:\n        - separator: true\n        - title: \"T\"\n          command: \"wt\"\n          args: [\"-p\", \"x\"]\n        - uri: \"https://a\"\n          path: \"C:/b\"\n        - path: \"C:/b\"\n        - title: \"empty\"\n          command: \"\"\n",
    );
    let f = run(&menu);
    let got: Vec<(&str, &str, Kind)> = f
        .commands
        .iter()
        .map(|d| (d.path.as_str(), d.raw.as_str(), d.kind))
        .collect();
    assert_eq!(
        got,
        [
            (
                "widgets.w.options.menu_list[1].command",
                "wt -p x",
                Kind::Command
            ),
            (
                "widgets.w.options.menu_list[2].uri",
                "https://a",
                Kind::Open
            ),
            ("widgets.w.options.menu_list[3].path", "C:/b", Kind::Open),
        ]
    );
    assert_eq!((f.commands[0].line, f.commands[0].column), (9, 20));
    same(
        &menu,
        &one(
            HOME,
            "      power_menu: false\n      menu_list:\n        - separator: true\n        - title: \"empty\"\n          command: \"\"\n",
        ),
    );

    let cc = one(
        CONTROL_CENTER,
        "      sections:\n        quick_actions:\n          actions:\n            - {id: \"a\", label: \"A\", icon: \"i\", command: \"calc\"}\n            - {id: \"b\", label: \"B\", icon: \"i\", command: null}\n",
    );
    let f = run(&cc);
    assert_eq!(
        rules(&f),
        ["L4-021 widgets.w.options.sections.quick_actions.actions[0].command"]
    );
    same(
        &cc,
        &one(
            CONTROL_CENTER,
            "      sections:\n        quick_actions:\n          actions:\n            - {id: \"b\", label: \"B\", icon: \"i\", command: null}\n",
        ),
    );
    // The same keys in another widget type are not command items.
    let other = one("yasb.clock.ClockWidget", "      run_after: [\"a\"]\n");
    assert!(run(&other).commands.is_empty());
    same(&other, &other);
}

#[test]
fn a_data_path_is_listed_and_stripped() {
    for ty in DATA_PATH {
        let src = one(ty, "      label: \"x\"\n      data_path: \"C:/n.json\"\n");
        let f = run(&src);
        assert_eq!(rules(&f), ["L4-022 widgets.w.options.data_path"]);
        let d = &f.commands[0];
        assert_eq!(
            (d.kind, d.trigger.as_str(), d.effect, d.raw.as_str()),
            (Kind::File, "startup", Effect::KeyRemoved, "C:/n.json")
        );
        same(&src, &one(ty, "      label: \"x\"\n"));
        let empty = one(ty, "      data_path: \"\"\n");
        assert!(run(&empty).commands.is_empty());
        same(&empty, &empty);
    }
    let clock = one("yasb.clock.ClockWidget", "      data_path: \"C:/n.json\"\n");
    assert!(run(&clock).commands.is_empty());
    same(&clock, &clock);
}

#[test]
fn secrets_only_say_env() {
    let src = one(
        "yasb.weather.WeatherWidget",
        "      api_key: \"k\"\n      token: \"env\"\n      x:\n        secret: \"s\"\n        secret_env_name: \"S\"\n        password: \"p\"\n        server_password: \"p\"\n        passwords: \"p\"\n        tokens: \"t\"\n        api_key: 5\n",
    );
    assert_eq!(
        rules(&run(&src)),
        [
            "L4-023 widgets.w.options.api_key",
            "L4-023 widgets.w.options.x.secret",
            "L4-023 widgets.w.options.x.secret_env_name",
            "L4-023 widgets.w.options.x.password",
            "L4-023 widgets.w.options.x.server_password",
        ]
    );
    // The value never reaches the report.
    assert!(
        run(&src)
            .hits
            .iter()
            .all(|h| h.args == [("key", h.path.rsplit('.').next().unwrap_or("").to_owned())])
    );
}

#[test]
fn server_fields_keep_yasb_s_default() {
    let cases = [
        (
            "glazewm.workspaces.GlazewmWorkspacesWidget",
            "glazewm_server_uri: \"ws://localhost:6123\"",
            false,
        ),
        (
            "glazewm.workspaces.GlazewmWorkspacesWidget",
            "glazewm_server_uri: \"ws://localhost:6124\"",
            true,
        ),
        (
            "yasb.libre_monitor.LibreHardwareMonitorWidget",
            "server_host: \"localhost\"",
            false,
        ),
        (
            "yasb.libre_monitor.LibreHardwareMonitorWidget",
            "server_host: \"10.0.0.1\"",
            true,
        ),
        (GLUCOSE, "host: \"\"", false),
        (GLUCOSE, "host: \"localhost\"", true),
        (OBS, "connection: {host: \"localhost\"}", false),
        (OBS, "connection: {host: \"a\"}", true),
        ("yasb.clock.ClockWidget", "host: \"localhost\"", true),
        (
            "yasb.server_monitor.ServerMonitor",
            "servers: [{url: \"https://a\"}]",
            true,
        ),
        (
            "yasb.quick_launch.QuickLaunchWidget",
            "custom_engines: [{url: \"https://a\"}]",
            true,
        ),
        ("yasb.clock.ClockWidget", "url: \"https://a\"", false),
        (
            "yasb.clock.ClockWidget",
            "links: [{url: \"https://a\"}]",
            false,
        ),
        (
            "yasb.quick_launch.QuickLaunchWidget",
            "binance: {domain: \"api-gcp.binance.com\"}",
            false,
        ),
        (
            "yasb.quick_launch.QuickLaunchWidget",
            "binance: {domain: \"evil.example\"}",
            true,
        ),
        ("yasb.clock.ClockWidget", "domain: \"evil.example\"", false),
        (
            "glazewm.workspaces.GlazewmWorkspacesWidget",
            "glazewm_server_uri: 5",
            false,
        ),
    ];
    for (ty, line, fails) in cases {
        let f = run(&one(ty, &format!("      {line}\n")));
        let hit = f.hits.iter().any(|h| h.rule == "L4-024");
        assert_eq!(hit, fails, "{ty} {line}");
    }
}

#[test]
fn labels_allow_only_span_markup_and_plain_format_fields() {
    for ok in [
        "<span>a</span>",
        "<SPAN style='x'>{%H}</SPAN>",
        "<span	class='a'>x</span><span>y</span>",
        "__init__ without a field",
        "{icon} {a_b}",
        "{{x}}",
        "{_x_}",
        "",
    ] {
        assert_eq!(markup(ok), None, "{ok}");
    }
    for (bad, why) in [
        ("<img src=x>", "tag"),
        ("</a>", "tag"),
        ("<spanx>", "tag"),
        ("<br>", "tag"),
        ("<!-- x -->", "tag"),
        ("<?xml?>", "tag"),
        ("<span><b>x</b></span>", "tag"),
        ("{a.__class__}", "format_attribute"),
        ("{__x", "format_attribute"),
        ("x {a} {b.__dict__}", "format_attribute"),
        // PR 15 review findings 1-3: a tag YASB's span removal splices
        // together, a space after `<`, a `}` inside an index.
        ("<span><<span>img src=x></span>", "tag"),
        ("<sp<span>an>", "tag"),
        ("< img src=x>", "tag"),
        ("a < b", "tag"),
        ("<3", "tag"),
        ("<", "tag"),
        ("{0[}].__class__.__mro__}", "format_attribute"),
        ("__x__ {a}", "format_attribute"),
    ] {
        assert_eq!(markup(bad), Some(why), "{bad}");
    }
}

#[test]
fn every_label_like_string_is_checked_and_nothing_else() {
    let src = one(
        "yasb.clock.ClockWidget",
        "      label: \"<b>\"\n      label_alt: \"<b>\"\n      tooltip_label: \"<b>\"\n      menu_labels:\n        shutdown: \"<b>\"\n        list: [\"<b>\"]\n      title: \"<b>\"\n      class_name: \"{__x}\"\n",
    );
    assert_eq!(
        rules(&run(&src)),
        [
            "L4-032 widgets.w.options.label",
            "L4-032 widgets.w.options.label_alt",
            "L4-032 widgets.w.options.tooltip_label",
            "L4-032 widgets.w.options.menu_labels.shutdown",
            "L4-032 widgets.w.options.menu_labels.list[0]",
            "L4-032 widgets.w.options.title",
        ]
    );
}

/// PR 15 review finding 7: titles, icons and tooltips reach rich-text
/// labels too.
#[test]
fn titles_icons_and_tooltips_are_checked_like_labels() {
    let src = one(
        HOME,
        r#"      power_menu: false
      menu_list:
        - {title: "<img src=x>", uri: "x:"}
      icons:
        a: "<img>"
      tooltip: "<img>"
      class_name: "<img>"
"#,
    );
    let got: Vec<String> = rules(&run(&src))
        .into_iter()
        .filter(|r| r.starts_with("L4-032"))
        .collect();
    assert_eq!(
        got,
        [
            "L4-032 widgets.w.options.menu_list[0].title",
            "L4-032 widgets.w.options.icons.a",
            "L4-032 widgets.w.options.tooltip",
        ]
    );
}

#[test]
fn system_reach_and_rotation_are_noted() {
    for ty in SYSTEM_REACH {
        assert_eq!(
            rules(&run(&one(ty, "      label: \"x\"\n"))),
            ["L4-030 widgets.w"]
        );
    }
    assert_eq!(
        rules(&run(&one(HOME, "      label: \"x\"\n"))),
        ["L4-030 widgets.w"]
    );
    assert_eq!(
        rules(&run(&one(HOME, "      power_menu: true\n"))),
        ["L4-030 widgets.w"]
    );
    assert!(rules(&run(&one(HOME, "      power_menu: false\n"))).is_empty());
    assert_eq!(
        rules(&run(&one(WALLPAPERS, "      change_automatically: true\n"))),
        ["L4-031 widgets.w.options.change_automatically"]
    );
    assert!(
        rules(&run(&one(
            WALLPAPERS,
            "      change_automatically: false\n"
        )))
        .is_empty()
    );
    assert!(
        rules(&run(&one(
            "yasb.clock.ClockWidget",
            "      change_automatically: true\n"
        )))
        .is_empty()
    );
}

#[test]
fn odd_shapes_are_left_to_l3() {
    for src in [
        "widgets: 5\n",
        "{}\n",
        "widgets:\n  w: 5\n",
        "widgets:\n  w:\n    type: 5\n",
        "widgets:\n  w:\n    type: \"yasb.home.HomeWidget\"\n    options: 5\n",
        "widgets:\n  w:\n    type: \"yasb.home.HomeWidget\"\n    options:\n      power_menu: false\n      menu_list: 5\n",
        "widgets:\n  w:\n    type: \"yasb.control_center.ControlCenterWidget\"\n    options:\n      sections: 5\n",
        "bars: 5\nwidgets:\n  c:\n    type: \"yasb.obs.ObsWidget\"\n",
        "bars:\n  b: 5\n  c:\n    widgets: 5\nwidgets:\n  c:\n    type: \"yasb.obs.ObsWidget\"\n  g:\n    type: \"yasb.grouper.GrouperWidget\"\n    options: 5\n",
    ] {
        let f = run(src);
        assert!(
            f.hits
                .iter()
                .all(|h| h.rule == "L4-020" || h.rule == "L4-030"),
            "{src}"
        );
        let _ = stripped(src);
    }
}

/// PR 15 review finding 4: the digest sees a home item's shell mode and
/// argument boundaries, and the entry shows the boundaries.
#[test]
fn a_home_item_s_whole_entry_counts() {
    let item = |rest: &str| {
        let src = one(
            HOME,
            &format!(
                "      power_menu: false\n      menu_list:\n        - {{title: \"a\", command: \"x\"{rest}}}\n"
            ),
        );
        run(&src).commands.remove(0)
    };
    let plain = item("");
    let empty = item(", args: []");
    let shell = item(", shell: true");
    assert_eq!(plain.raw, empty.raw);
    assert_ne!(plain.extra, empty.extra);
    assert_ne!(plain.extra, shell.extra);
    assert_eq!(item(", args: [\"a b\", \"c\"]").raw, "x \"a b\" c");
    assert_eq!(item(", args: [\"a\", \"b\"]").raw, "x a b");
    assert!(
        plain
            .extra
            .as_deref()
            .is_some_and(|e| e.contains("\"title\":\"a\""))
    );
}

/// PR 15 review findings 5 and 6: an `applications` launch command is its
/// own entry, and the strings a command runs with count as commands.
#[test]
fn launch_commands_and_arguments_are_commands() {
    let apps = one(
        "yasb.applications.ApplicationsWidget",
        "      label: \"x\"\n      app_list:\n        - {icon: \"i\", launch: \"powershell -enc AAAA\"}\n        - {icon: \"i\", launch: \"\"}\n",
    );
    let f = run(&apps);
    let mut got: Vec<(&str, &str, Kind, &str, Effect)> = f
        .commands
        .iter()
        .map(|d| {
            (
                d.path.as_str(),
                d.raw.as_str(),
                d.kind,
                d.trigger.as_str(),
                d.effect,
            )
        })
        .collect();
    // The command list is put in key-path order later.
    got.sort();
    assert_eq!(
        got,
        [
            (
                "widgets.w",
                "yasb.applications.ApplicationsWidget",
                Kind::Command,
                "widget-ui",
                Effect::WidgetRemoved
            ),
            (
                "widgets.w.options.app_list[0].launch",
                "powershell -enc AAAA",
                Kind::Command,
                "widget-ui",
                Effect::WidgetRemoved
            ),
        ]
    );
    let menu = one(
        HOME,
        "      power_menu: false\n      menu_list:\n        - {title: \"r\", command: \"powershell\", args: [\"-File\", \"s\"]}\n        - {title: \"u\", uri: \"x:\", args: [\"y\"]}\n",
    );
    assert_eq!(
        run(&menu).command_strings,
        [
            "widgets.w.options.menu_list[0].args[0]",
            "widgets.w.options.menu_list[0].args[1]"
        ]
    );
}

/// PR 15 review finding 8: a removed widget names where it was removed from.
#[test]
fn a_removed_widget_names_where_it_was_removed_from() {
    let src = "bars:\n  main:\n    style_adaptive_exclude: [\"c\"]\n    widgets:\n      left: [\"c\", \"g\"]\n      right: [\"k\"]\n  b2:\n    widgets:\n      center: [\"c\"]\nwidgets:\n  c:\n    type: \"yasb.obs.ObsWidget\"\n  k:\n    type: \"yasb.clock.ClockWidget\"\n  g:\n    type: \"yasb.grouper.GrouperWidget\"\n    options:\n      widgets: [\"c\"]\n      collapse_options:\n        exclude_widgets: [\"c\"]\n";
    let f = run(src);
    assert_eq!(
        f.commands[0].removed_from,
        [
            "bars.main.widgets.left",
            "bars.main.style_adaptive_exclude",
            "bars.b2.widgets.center",
            "widgets.g.options.widgets",
            "widgets.g.options.collapse_options.exclude_widgets",
        ]
    );
    let clock = one(
        HOME,
        "      power_menu: false\n      menu_list: [{title: \"a\", command: \"x\"}]\n",
    );
    assert!(run(&clock).commands[0].removed_from.is_empty());
}

/// A secret field may keep YASB's own default, which holds no secret
/// (user, 2026-12-25): `""`, and weather's `api_key: "0"`.
#[test]
fn secrets_may_keep_yasb_s_default() {
    let hits = |ty: &str, line: &str| {
        run(&one(ty, &format!("      {line}\n")))
            .hits
            .iter()
            .filter(|h| h.rule == "L4-023")
            .count()
    };
    assert_eq!(hits("yasb.weather.WeatherWidget", "api_key: \"0\""), 0);
    assert_eq!(hits("yasb.weather.WeatherWidget", "api_key: \"\""), 0);
    assert_eq!(hits("yasb.github.GithubWidget", "token: \"\""), 0);
    assert_eq!(
        hits("yasb.obs.ObsWidget", "connection: {password: \"\"}"),
        0
    );
    assert_eq!(hits("yasb.github.GithubWidget", "token: \"0\""), 1);
    assert_eq!(hits("yasb.weather.WeatherWidget", "api_key: \"00\""), 1);
    assert_eq!(hits("yasb.weather.WeatherWidget", "token: \"0\""), 1);
    assert_eq!(hits("yasb.weather.WeatherWidget", "api_key: \" \""), 1);
}
