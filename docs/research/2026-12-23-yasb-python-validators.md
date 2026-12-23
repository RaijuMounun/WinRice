# YASB 2.0.9: Python validators not captured by schema.json

- Date: 2026-12-23
- Source: `amnweb/yasb`, tag v2.0.9, commit `b3202da613d1a50e31ecb22d2224f327bf5643b1`
- Method: listed `src/core/validation/` with the GitHub tree API (not truncated), downloaded all 65 `.py` files with curl, read every one as text. Schema coverage was checked against `crates/winrice-core/data/yasb-2.0.9/schema.json`. Nothing was executed, so statements about pydantic runtime behaviour come from reading the code and pydantic v2 semantics, not from a test.
- Paths below are relative to `src/core/validation/`. Line numbers are those of the decorator or method definition.

## Validators and hooks

| file:line | model.field (or model) | kind | what it does | refuses input? | schema.json covers it? |
|---|---|---|---|---|---|
| `bar.py:39` | `BarDimensions.width` | field, after | int must be >= 0. A string must be `auto` or digits followed by `%` (`str.isdigit`). So `"abc"`, `"300"` (quoted), `"300px"`, `"50.5%"`, `"-5%"` and `-1` are refused; `"200%"` passes. | yes | no (`string` or `integer`) |
| `widgets/yasb/audio_visualizer.py:48` | `AudioVisualizerConfig.edge_fade` | field, after | A list must have exactly two items. Negative numbers (single or in the list) are clamped to 0. | yes (list length); rewrites (negatives) | partly (types only, no length, no minimum) |
| `widgets/yasb/audio_visualizer.py:57` | `AudioVisualizerConfig` (`freq_min`, `freq_max`) | model, after | `freq_min` must be less than `freq_max`. Defaults count: setting only `freq_min >= 12000` or only `freq_max <= 50` fails. | yes | no (only each field's 20..24000 range) |
| `widgets/yasb/control_center.py:39` | `QuickActionsSectionConfig.actions` (`sections.quick_actions.actions`) | field, after | Action `id` values must be unique. | yes | no |
| `widgets/yasb/server_monitor.py:57` | `ServerMonitorConfig.servers` | field, before | Old format: if the **first** item is a string, every item becomes `{name: s, url: s}` and falsy items are dropped. Logs a warning. A mapping later in such a list becomes `name: {...}` and then fails type validation. | rewrites | no. The schema is **stricter**: it refuses the string list that YASB accepts |
| `widgets/yasb/vscode.py:50` | `VSCodeConfig` | model, before | Copies `folder_icon` / `file_icon` into `icons.folder` / `icons.file` (an existing `icons.*` value wins); `hide_folder_icon: true` / `hide_file_icon: true` set the icon to `""`. Replaces a non-mapping `icons` (for example `null` or a string) with `{}` before copying. | rewrites (never raises itself; a copied non-string value then fails type validation) | no. The schema is **stricter**: it refuses the old keys and a non-object `icons` |
| `widgets/yasb/clock.py:40` | `ClockIcons` (RootModel) | `model_post_init` hook (runs after validation) | Keys must match `^clock_\d{2}$`. **Not reached by config validation:** `ClockConfig.icons` is a plain `dict[str, str]` and nothing under `core/validation/` references `ClockIcons` (the clock widget module does not either). | yes, but only if the class were instantiated | no (not needed: YASB does not apply it to `icons`) |
| `utilities.py:11` | `PreserveOrderMixin` (used by `PowerMenuButtonsConfig`) | model, wrap | Remembers the input key order so `model_dump` keeps it (button order). Changes no value. | no | not applicable |
| `widgets/base_model.py:12` | `CustomBaseModel._check_deprecations` (every model that derives from it) | model, before | **Handled already** (deprecation registry). Calls `deprecation.handle_deprecated_fields`: drops or renames deprecated keys that are not model fields, mutating the input. | rewrites | no (handled by WinRice's deprecation rules) |

## Annotated types (not validators, but refuse more than the schema says)

| file:line | model.field | kind | what it does | refuses input? | schema.json covers it? |
|---|---|---|---|---|---|
| `widgets/yasb/brightness.py:60` | `BrightnessConfig.auto_light_night_start_time` | `Annotated[time, WithJsonSchema]` type | Parsed as `datetime.time`; `WithJsonSchema` hides that and exports plain `string`. `"abc"` or `"25:00"` are refused. Numbers are accepted as seconds since midnight. | yes; rewrites (to `time`) | partly (`string` only; refuses the numbers YASB accepts) |
| `widgets/yasb/brightness.py:61` | `BrightnessConfig.auto_light_night_end_time` | same | same | yes; rewrites | partly |

## Related observations (not validators)

These came up while reading. None has been verified by running YASB.

- `widgets/base_model.py:10`: `extra="forbid", validate_default=True` on every `CustomBaseModel`. The schema shows the first as `additionalProperties: false`. The second means field validators also run on defaults.
- `widgets/yasb/notes.py:23-26`: `NotesIconsConfig` has `populate_by_name=True` and `copy_icon` with alias `copy`. YASB accepts both `copy` and `copy_icon`; the schema only allows `copy` (stricter).
- `widgets/yasb/pomodoro.py:14`: `break_` has alias `break` and no `populate_by_name`, so only `break` is accepted. The schema matches.
- `widgets/yasb/cpu.py:57`, `gpu.py:58`, `memory.py:57`, `libre_monitor.py:40`: `histogram_icons` length 9 is a `Field` constraint; the schema has `minItems`/`maxItems` (checked for CPU).
- Pydantic lax mode accepts some types the schema refuses (for example `"5"` or `true` for an `int`, `"yes"` for a `bool`). For `BarDimensions.width`, `true` would likely become `1`.
- YAML: if YASB's loader follows YAML 1.1 (PyYAML `safe_load`), an unquoted `20:00` is the integer 1200, which `time` would read as 00:20:00. The loader was not checked.
- A rule for `width` that only allows ASCII digits would be slightly stricter than `str.isdigit`, which also accepts other Unicode digits.
- `widgets/yasb/cava.py:43`: `CavaConfig.edge_fade` has the same type as the audio visualizer's but **no** validator here. Widget code may clamp or check it at runtime.

## Checked files with no validators

- `config.py`
- `deprecation.py`
- `export_schema.py`
- `widgets/glazewm/binding_mode.py`
- `widgets/glazewm/tiling_direction.py`
- `widgets/glazewm/workspaces.py`
- `widgets/komorebi/active_layout.py`
- `widgets/komorebi/control.py`
- `widgets/komorebi/stack.py`
- `widgets/komorebi/workspaces.py`
- `widgets/yasb/active_window.py`
- `widgets/yasb/applications.py`
- `widgets/yasb/battery.py`
- `widgets/yasb/bluetooth.py`
- `widgets/yasb/cava.py`
- `widgets/yasb/claude_usage.py`
- `widgets/yasb/codex_usage.py`
- `widgets/yasb/copilot.py`
- `widgets/yasb/cpu.py`
- `widgets/yasb/custom.py`
- `widgets/yasb/disk.py`
- `widgets/yasb/dnd.py`
- `widgets/yasb/github.py`
- `widgets/yasb/glucose_monitor.py`
- `widgets/yasb/gpu.py`
- `widgets/yasb/grouper.py`
- `widgets/yasb/home.py`
- `widgets/yasb/language.py`
- `widgets/yasb/launchpad.py`
- `widgets/yasb/libre_monitor.py`
- `widgets/yasb/media.py`
- `widgets/yasb/media_lite.py`
- `widgets/yasb/memory.py`
- `widgets/yasb/microphone.py`
- `widgets/yasb/notes.py`
- `widgets/yasb/notifications.py`
- `widgets/yasb/obs.py`
- `widgets/yasb/open_meteo.py`
- `widgets/yasb/pomodoro.py`
- `widgets/yasb/power_menu.py`
- `widgets/yasb/power_plan.py`
- `widgets/yasb/quick_launch.py`
- `widgets/yasb/recycle_bin.py`
- `widgets/yasb/systray.py`
- `widgets/yasb/taskbar.py`
- `widgets/yasb/todo.py`
- `widgets/yasb/traffic.py`
- `widgets/yasb/update_check.py`
- `widgets/yasb/volume.py`
- `widgets/yasb/wallpapers.py`
- `widgets/yasb/weather.py`
- `widgets/yasb/whkd.py`
- `widgets/yasb/wifi.py`
- `widgets/yasb/window_controls.py`
- `widgets/yasb/window_switcher.py`
- `widgets/yasb/windows_desktops.py`

`deprecation.py` holds the registry and `handle_deprecated_fields` (called by `_check_deprecations` above) but declares no pydantic validator.

## Not checked

- Code outside `src/core/validation/`, except `src/core/widgets/yasb/clock.py` (searched for `ClockIcons` only): the config loader, any `validation_schema` model defined elsewhere, and runtime checks in widget code that could refuse or alter values after validation.
