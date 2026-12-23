//! YASB v2.0.9's deprecation registry (`core/validation/deprecation.py`),
//! copied entry by entry (spec 004 §5.4; research
//! `2026-12-18-yasb-deprecation.md`). Changes only with the YASB pin.

/// Removed wherever they appear, unless the model defines the key.
pub const GLOBAL: &[&str] = &[
    "container_padding",
    "label_shadow",
    "container_shadow",
    "btn_shadow",
    "app_title_shadow",
    "app_icon_shadow",
    "unpinned_shadow",
    "pinned_shadow",
    "unpinned_vis_btn_shadow",
    "animation",
];

/// Removed in mappings of one model class.
pub const SCOPED: &[(&str, &str)] = &[
    ("BarBlurEffect", "acrylic"),
    ("BarAlignment", "center"),
    ("VSCodeMenuConfig", "distance"),
    ("VSCodeConfig", "max_field_size"),
    ("VSCodeConfig", "folder_icon"),
    ("VSCodeConfig", "file_icon"),
    ("VSCodeConfig", "hide_folder_icon"),
    ("VSCodeConfig", "hide_file_icon"),
    ("BrightnessMenuConfig", "distance"),
    ("ClockCalendarConfig", "distance"),
    ("GroupLabelConfig", "distance"),
    ("ServerMonitorMenuConfig", "distance"),
    ("NotesMenuConfig", "max_title_size"),
    ("AudioMenuConfig", "distance"),
    ("WeatherCardConfig", "distance"),
    ("HomeConfig", "distance"),
    ("GlazewmWorkspacesConfig", "hide_empty_workspaces"),
    ("BrightnessConfig", "hide_unsupported"),
    ("YasbConfig", "env_file"),
    ("GalleryConfig", "lazy_load_delay"),
    ("GalleryConfig", "enable_cache"),
    ("GalleryConfig", "lazy_load"),
    ("GalleryConfig", "lazy_load_fadein"),
    ("GalleryConfig", "enabled"),
    ("GalleryConfig", "blur"),
    ("GalleryConfig", "image_per_page"),
    ("GalleryConfig", "gallery_columns"),
    ("GalleryConfig", "show_buttons"),
    ("GalleryConfig", "image_spacing"),
    ("GalleryConfig", "respect_work_area"),
    ("GalleryConfig", "horizontal_position"),
    ("GalleryConfig", "vertical_position"),
    ("GalleryConfig", "position_offset"),
    ("AnimationConfig", "type"),
    ("PowerPlanConfig", "update_interval"),
];

/// Renamed in mappings of one model class: (class, old, new).
pub const RENAMED: &[(&str, &str, &str)] = &[
    ("ActiveLayoutIconsConfig", "maximised", "maximized"),
    ("VolumeConfig", "volume_icons", "icons"),
];

/// What the registry says about `key` in a mapping of class `class`, for a
/// key the class doesn't define.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Remove,
    Rename(&'static str),
}

/// The registry entry for `key` in class `class`, if any.
#[must_use]
pub fn fate(class: &str, key: &str) -> Option<Fate> {
    if let Some((_, _, new)) = RENAMED.iter().find(|(c, k, _)| *c == class && *k == key) {
        return Some(Fate::Rename(new));
    }
    let scoped = SCOPED.iter().any(|(c, k)| *c == class && *k == key);
    (scoped || GLOBAL.contains(&key)).then_some(Fate::Remove)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_sizes_match_the_pinned_file() {
        // deprecation.py at v2.0.9: 10 global, 35 scoped, 2 renames.
        assert_eq!((GLOBAL.len(), SCOPED.len(), RENAMED.len()), (10, 35, 2));
    }

    #[test]
    fn fate_reads_each_list() {
        assert_eq!(fate("Anything", "label_shadow"), Some(Fate::Remove));
        assert_eq!(fate("GalleryConfig", "blur"), Some(Fate::Remove));
        assert_eq!(fate("BarConfig", "blur"), None, "scoped to its class");
        assert_eq!(
            fate("VolumeConfig", "volume_icons"),
            Some(Fate::Rename("icons"))
        );
        assert_eq!(fate("BatteryConfig", "volume_icons"), None);
        assert_eq!(fate("VolumeConfig", "icons"), None);
    }
}
