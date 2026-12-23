# YASB v2.0.9 deprecation registry and how it is applied

Date: 2026-12-18. Source: YASB tag v2.0.9, commit b3202da613d1a50e31ecb22d2224f327bf5643b1 (MIT), files
`src/core/validation/deprecation.py`, `src/core/validation/widgets/base_model.py`, `schema.json`
(raw.githubusercontent.com at that commit). Read by a web-fetch subagent; `deprecation.py` and
`base_model.py` in full, `schema.json` (412,208 characters) at its start, root and the definitions below.
Not read: `bar.py` and the widget model modules.

## Registry (all entries)

Global (`DEPRECATED_FIELDS`), removed wherever they appear, at any nesting level:
`container_padding`, `label_shadow`, `container_shadow`, `btn_shadow`, `app_title_shadow`, `app_icon_shadow`,
`unpinned_shadow`, `pinned_shadow`, `unpinned_vis_btn_shadow`, `animation`. Each message says to use CSS instead.
`RENAMED_FIELDS` (global renames) is empty.

Scoped (`SCOPED_DEPRECATED_FIELDS`, by pydantic class name), removed:

| Class | Keys |
| :- | :- |
| BarBlurEffect | acrylic |
| BarAlignment | center (use `align`) |
| VSCodeMenuConfig, BrightnessMenuConfig, ClockCalendarConfig, GroupLabelConfig, ServerMonitorMenuConfig, AudioMenuConfig, WeatherCardConfig, HomeConfig | distance (use `offset_top`) |
| VSCodeConfig | max_field_size, folder_icon, file_icon, hide_folder_icon, hide_file_icon |
| NotesMenuConfig | max_title_size |
| GlazewmWorkspacesConfig | hide_empty_workspaces |
| BrightnessConfig | hide_unsupported |
| YasbConfig | env_file |
| GalleryConfig | lazy_load_delay, enable_cache, lazy_load, lazy_load_fadein, enabled, blur, image_per_page, gallery_columns, show_buttons, image_spacing, respect_work_area, horizontal_position, vertical_position, position_offset |
| AnimationConfig | type (TaskbarWidget) |
| PowerPlanConfig | update_interval |

Scoped renames (`SCOPED_RENAMED_FIELDS`): `ActiveLayoutIconsConfig.maximised` -> `maximized`,
`VolumeConfig.volume_icons` -> `icons`.

## Mechanism

- `CustomBaseModel` (every config model) has `@model_validator(mode="before")` `_check_deprecations`, which
  returns `handle_deprecated_fields(cls, data)`. It runs before field validation; the models are
  `extra="forbid"`, so without it these keys would be errors.
- `handle_deprecated_fields`: does nothing if `data` isn't a dict. Merges the global and the class's scoped
  entries (`cls.__name__`). For each key: **skipped if it is a real field of that model**
  (`if key in cls.model_fields: continue`), so the global `animation` is kept by models that define it.
  A removed key is logged (`[DEPRECATED] ...`) and deleted. A renamed key is logged; its value moves to the new
  key only if the new key is absent, else the old value is dropped; the old key is deleted.
- Scope is the class name, not a YAML path. Each nested model runs its own validator, so globals apply at every
  level and scoped entries wherever that class validates a dict. `animation.type` is the `AnimationConfig.type`
  entry; there is no dotted-path matching.
- `yasbc migrate-config` (`migrate_config`) applies the same registry by YAML path as a text edit of the file;
  WinRice doesn't use it.

## schema.json

- `$defs` keys are the pydantic class names (BarBlurEffect, BarAlignment, GalleryConfig, AnimationConfig,
  ActiveLayoutIconsConfig, VSCodeMenuConfig seen verbatim; VolumeConfig per summary). Objects have
  `additionalProperties: false`.
- Root title is `ExportYasbConfig` (not `YasbConfig`); same field names as `YasbConfig`, `required: ["widgets"]`,
  `additionalProperties: false`. At runtime the root is validated as `YasbConfig`.
- `widgets` is a map whose values are `anyOf` per-widget `*Entry` definitions; each has `type` with a `const`
  (`"yasb.battery.BatteryWidget"`) and `options: {"$ref": "#/$defs/BatteryConfig"}`, `required: ["type", "options"]`.
  The entries themselves don't set `additionalProperties`.
- No `$schema` key, so no draft is declared.

## To check before step 4

- `$defs.VolumeConfig` was seen only through a summary; confirm it (and `ActiveLayoutIconsConfig`'s `maximized`) verbatim in `schema.json` when it is vendored, since DP-002 depends on them.
- `bar.py` and the widget model modules were not read; the step 4 walk is checked against the vendored `schema.json` itself.

## Checked on the vendored file (2026-12-18, step 4)

Vendored as `crates/winrice-core/data/yasb-2.0.9/schema.json`, 412,208 bytes,
SHA-256 `d090e344c67ba3253d418cbdf09a7d12377b3564f9c81f516db5a83cb83357e4`.
- 346 `$defs`; all 19 classes the registry names exist. `VolumeConfig` has `icons` (array of strings or
  string map) and no `volume_icons`; `ActiveLayoutIconsConfig` has `maximized` and no `maximised`.
- `AnimationConfig` has only `enabled` and `duration`, so its scoped `type` entry applies.
- The global `animation` is a real field of 13 models (`BarConfig` and the progress-bar configs), kept there.
- The only `anyOf` with more than one `$ref` is the root `widgets` map (59 `*Entry` branches, told apart by the
  `type` const), so the spec's "more than one `$def` branch fits" case doesn't occur in 2.0.9.
- The 59 `*Entry` objects don't set `additionalProperties: false`; every other object does.
- Keywords used (schema positions only): `$defs`, `$ref`, `additionalProperties`, `anyOf`, `const`, `enum`,
  `exclusiveMinimum`, `items`, `maxItems`, `minItems`, `maximum`, `minimum`, `properties`, `required`, `type`,
  plus the annotations `default`, `title`, `description`. No `pattern`, `format`, `oneOf`, `allOf` or `$schema`.
  Types: string, object, boolean, array, integer, null, number.
