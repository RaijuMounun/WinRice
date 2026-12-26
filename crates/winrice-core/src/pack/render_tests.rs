use super::*;

fn outputs(yaml: &str, css: Option<&str>) -> Outputs {
    Outputs {
        config_with: yaml.to_owned(),
        config_without: format!("{yaml}#"),
        styles: css.map(str::to_owned),
    }
}

fn folders(id: &str) -> Option<String> {
    match id {
        "bar" => Some("C:\\Users\\Şule Ak\\WinRice\\bar".to_owned()),
        "walls" => Some(stand_in("walls")),
        _ => None,
    }
}

#[test]
fn both_outputs_are_rendered() {
    let o = outputs(
        "\"a\": \"${COMPONENT}/assets/x.png\"\n\"b\": \"${COMPONENT:walls}\"\n",
        Some("a { image:url(\"${COMPONENT}/assets/x.png\") }\n"),
    );
    let r = render(&o, "bar", &folders).expect("render");
    assert_eq!(
        r.config_with,
        "\"a\": \"C:/Users/\\u015Eule Ak/WinRice/bar/assets/x.png\"\n\"b\": \"C:/WinRice/packs/walls\"\n"
    );
    assert_eq!(r.config_without, format!("{}#", r.config_with));
    assert_eq!(
        r.styles.as_deref(),
        Some("a { image:url(\"C:/Users/Şule Ak/WinRice/bar/assets/x.png\") }\n")
    );
    // No placeholder, no change; no styles, none.
    let plain = outputs("\"a\": 1\n", None);
    assert_eq!(render(&plain, "bar", &folders), Ok(plain));
}

#[test]
fn a_folder_yasb_would_misread_is_refused() {
    let o = outputs("\"a\": \"${COMPONENT}\"\n", None);
    for bad in [
        "relative/bar",
        "C:",
        "C:/",
        "C:/x/",
        "//server/share/bar",
        "C:/a//b",
        "C:/a/*b",
        "C:/a\"b",
        "C:/a'b",
        "C:/a(b",
        "C:/a)b",
        "C:/a$b",
        "C:/a#11223344",
        "C:/a\nb",
        "1:/a",
    ] {
        let f = |_: &str| Some(bad.to_owned());
        assert_eq!(
            render(&o, "bar", &f),
            Err(RenderError::BadFolder(bad.to_owned())),
            "{bad:?}"
        );
    }
    let f = |_: &str| Some("D:\\a b\\c".to_owned());
    assert_eq!(
        render(&o, "bar", &f).map(|r| r.config_with),
        Ok("\"a\": \"D:/a b/c\"\n".to_owned())
    );
}

#[test]
fn unknown_components_and_broken_placeholders_are_errors() {
    let r = |t: &str| render(&outputs(t, None), "bar", &folders);
    assert_eq!(
        r("${COMPONENT:nope}/x"),
        Err(RenderError::UnknownComponent("nope".to_owned()))
    );
    assert_eq!(r("${COMPONENT"), Err(RenderError::BadPlaceholder));
    assert_eq!(r("${COMPONENT:bar"), Err(RenderError::BadPlaceholder));
    assert_eq!(r("${COMPONENTS}"), Err(RenderError::BadPlaceholder));
    assert_eq!(
        render(&outputs("x", Some("${COMPONENT:nope}")), "bar", &folders),
        Err(RenderError::UnknownComponent("nope".to_owned()))
    );
    assert_eq!(
        RenderError::BadFolder("x".to_owned()).to_string(),
        "folder \"x\" can't be written into a YASB config"
    );
    assert_eq!(
        RenderError::UnknownComponent("x".to_owned()).to_string(),
        "no folder for component `x`"
    );
    assert_eq!(
        RenderError::BadPlaceholder.to_string(),
        "malformed placeholder"
    );
}
