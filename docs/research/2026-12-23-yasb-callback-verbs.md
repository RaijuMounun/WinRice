# YASB v2.0.9 callback verbs per widget type

Researched 2026-12-23. Machine-readable list: `crates/winrice-core/data/yasb-2.0.9/callback-verbs.json`. Replaces the coarse verb list in `2026-12-02-yasb-config-reference.md` section 4.

## Source and method

- Source: https://github.com/amnweb/yasb, tag `v2.0.9`, commit `b3202da613d1a50e31ecb22d2224f327bf5643b1`. All paths below are under `src/core/` of that tag.
- Read all `src/**/*.py` of the tag as text; nothing was executed. `register_callback` calls were extracted per widget class with Python `ast` (line numbers come from it) and checked against a grep of the whole widget tree. Handlers and early returns were read by hand.
- Type names are the 59 `*Entry` `type` constants of the vendored `schema.json`; each matches one `BaseWidget` subclass. No widget inherits from another widget, so no verbs come from a parent class other than `BaseWidget`.

## Base verbs (every widget)

| Verb | Registered | Behaviour |
| :- | :- | :- |
| `default` | widgets/base.py:60 | nothing |
| `do_nothing` | widgets/base.py:61 | nothing |
| `exec` | widgets/base.py:62 | **strip.** `_cb_execute_subprocess` (base.py:150-154): `quick_settings`, `notification_center`, `search`, `widget`, `start_menu`, `launcher` synthesize keystrokes; anything else is `subprocess.Popen(..., shell=True)`. `CustomWidget` overrides it (custom.py:189): formats args with the exec data and uses `exec_options.use_shell`/`encoding` |

## Parsing (`_run_callback`, widgets/base.py:129-145)

- If the string contains a space: tokens = `re.findall(r'".+?"|[^ ]+', s)`, each `strip('"')`; first token is the verb, the rest are positional arguments. Otherwise the whole string is the verb.
- So `"exec" calc` (quoted verb) and leading spaces still run `exec`; a tab is not a separator. A string of only spaces raises `IndexError` before the `try`.
- Unknown verb: `KeyError`, logged, nothing runs. Wrong argument count: `TypeError`, logged, nothing runs.
- Arguments are passed to the handler. Handlers that accept them: `exec`, `switch_desktop`, `move_window_to`, `delete_desktop`, `change_wallpaper`, `update_label` of `weather`/`open_meteo` (`update_class`), `clock` `toggle_alarm`.

## Risk labels

- **strip**: the handler itself starts a process, opens a URL/file/app, deletes, closes or moves windows, or controls OBS.
- **indirect**: opens UI from which a further user click can do one of those.
- **state**: changes system or app state outside the strip criteria; a policy choice.
- Unlabelled verbs only change what the bar shows (labels, popups with information, timers).

## Widgets

Every widget also has `default`, `do_nothing`, `exec` (above). "cb" = the options have `callbacks`; "kb" = they have `keybindings`.

### `glazewm.binding_mode.GlazewmBindingModeWidget`

`widgets/glazewm/binding_mode.py` (class line 15); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 44 |  |  |
| `disable_binding_mode` | 45 |  | **state**: sends a disable-binding-mode command to GlazeWM |
| `next_binding_mode` | 46 |  | **state**: enables a GlazeWM binding mode (changes the WM's keymap) |
| `prev_binding_mode` | 47 |  | **state**: same, previous mode |

### `glazewm.tiling_direction.GlazewmTilingDirectionWidget`

`widgets/glazewm/tiling_direction.py` (class line 15); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `glazewm.workspaces.GlazewmWorkspacesWidget`

`widgets/glazewm/workspaces.py` (class line 323); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `komorebi.active_layout.ActiveLayoutWidget`

`widgets/komorebi/active_layout.py` (class line 49); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `next_layout` | 82 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `workspace-layout`; re-tiles (moves) windows |
| `prev_layout` | 83 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `workspace-layout`; re-tiles (moves) windows |
| `flip_layout` | 84 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `flip-layout`; moves windows |
| `flip_layout_horizontal` | 85 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `flip-layout`; moves windows |
| `flip_layout_vertical` | 86 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `flip-layout`; moves windows |
| `flip_layout_horizontal_and_vertical` | 87 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `flip-layout`; moves windows |
| `first_layout` | 90 |  | **strip**: starts `komorebic.exe` (services/komorebi/client.py) `workspace-layout`; re-tiles (moves) windows |
| `toggle_tiling` | 91 |  | **strip**: runs a `shell=True` command line: `komorebic focus-monitor-at-cursor && komorebic toggle-tiling`; changes window placement |
| `toggle_float` | 92 |  | **strip**: runs a `shell=True` command line: `komorebic focus-monitor-at-cursor && komorebic toggle-float`; changes window placement |
| `toggle_monocle` | 93 |  | **strip**: runs a `shell=True` command line: `komorebic focus-monitor-at-cursor && komorebic toggle-monocle`; changes window placement |
| `toggle_maximize` | 94 |  | **strip**: runs a `shell=True` command line: `komorebic focus-monitor-at-cursor && komorebic toggle-maximize`; changes window placement |
| `toggle_pause` | 95 |  | **strip**: runs a `shell=True` command line: `komorebic focus-monitor-at-cursor && komorebic toggle-pause`; pauses/resumes the window manager |
| `toggle_layout_menu` | 96 |  | **indirect**: menu whose entries run the layout commands above |

### `komorebi.control.KomorebiControlWidget`

`widgets/komorebi/control.py` (class line 36); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_menu` | 61 |  | **indirect**: menu that starts, stops and reloads komorebi (and ahk/whkd/masir) |

### `komorebi.stack.StackWidget`

`widgets/komorebi/stack.py` (class line 115); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `komorebi.workspaces.WorkspaceWidget`

`widgets/komorebi/workspaces.py` (class line 209); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `yasb.active_window.ActiveWindowWidget`

`widgets/yasb/active_window.py` (class line 52); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 94 |  |  |

### `yasb.applications.ApplicationsWidget`

`widgets/yasb/applications.py` (class line 16); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `yasb.audio_visualizer.AudioVisualizerWidget`

`widgets/yasb/audio_visualizer.py` (class line 84); cb: yes; kb: yes.

Base verbs only.

### `yasb.battery.BatteryWidget`

`widgets/yasb/battery.py` (class line 14); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `update_label` | 30 |  |  |
| `toggle_label` | 31 |  |  |

### `yasb.bluetooth.BluetoothWidget`

`widgets/yasb/bluetooth.py` (class line 20); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 45 |  |  |
| `toggle_menu` | 46 |  | **indirect**: menu; connects devices, opens Settings with `os.startfile` |

### `yasb.brightness.BrightnessWidget`

`widgets/yasb/brightness.py` (class line 19); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 52 |  |  |
| `toggle_level_next` | 53 |  | **state**: sets screen brightness |
| `toggle_level_prev` | 54 |  | **state**: sets screen brightness |
| `toggle_brightness_menu` | 55 |  |  |

### `yasb.cava.CavaWidget`

`widgets/yasb/cava.py` (class line 375); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `reload_cava` | 433 | only if `cava` is on PATH (early return, cava.py:424-427) | **strip**: stops and restarts the `cava` process |

### `yasb.claude_usage.ClaudeUsageWidget`

`widgets/yasb/claude_usage.py` (class line 69); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 113 |  |  |
| `toggle_menu` | 114 |  |  |
| `refresh` | 115 |  | **state**: forced network fetch (usage and status) |

### `yasb.clock.ClockWidget`

`widgets/yasb/clock.py` (class line 377); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 410 |  |  |
| `update_label` | 411 |  |  |
| `next_timezone` | 412 |  |  |
| `toggle_calendar` | 413 |  |  |
| `context_menu` | 414 |  |  |
| `timer_tick` | 415 |  |  |
| `toggle_timer` | 416 |  |  |
| `toggle_alarm` | 417 | signature takes `alarm`, `checked` (args would error) |  |

### `yasb.codex_usage.CodexUsageWidget`

`widgets/yasb/codex_usage.py` (class line 134); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 192 |  |  |
| `toggle_menu` | 193 |  |  |
| `refresh` | 194 |  | **strip**: forces a fetch that spawns a `codex` subprocess (services/codex_usage/codex_api.py:284) |

### `yasb.control_center.ControlCenterWidget`

`widgets/yasb/control_center.py` (class line 27); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_menu` | 71 |  | **indirect**: panel with quick actions (`shell_open` on configured commands) and system/power controls |

### `yasb.copilot.CopilotWidget`

`widgets/yasb/copilot.py` (class line 298); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 317 |  |  |
| `toggle_popup` | 318 |  |  |
| `refresh` | 319 |  | **state**: forced network fetch |

### `yasb.cpu.CpuWidget`

`widgets/yasb/cpu.py` (class line 17); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 37 |  |  |
| `toggle_menu` | 38 |  |  |

### `yasb.custom.CustomWidget`

`widgets/yasb/custom.py` (class line 68); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 85 |  |  |
| `exec_custom` | 86 |  | **strip**: runs `exec_options.run_cmd` in a subprocess |

### `yasb.disk.DiskWidget`

`widgets/yasb/disk.py` (class line 34); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 47 |  |  |
| `toggle_group` | 48 |  | **indirect**: popup; clicking a drive opens it with `os.startfile` |
| `update_label` | 49 |  |  |

### `yasb.dnd.DndWidget`

`widgets/yasb/dnd.py` (class line 14); cb: yes; kb: no.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 29 |  |  |
| `toggle_status` | 30 |  | **state**: changes Windows Do Not Disturb |
| `cycle_status` | 31 |  | **state**: changes Windows Do Not Disturb |

### `yasb.github.GithubWidget`

`widgets/yasb/github.py` (class line 80); cb: no; kb: yes.

No `callbacks` option; left = `toggle_menu`, right = `toggle_label` are hard-coded (github.py:105-107).

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 102 |  |  |
| `toggle_menu` | 103 |  | **indirect**: menu; items and the sign-in dialog open URLs |

### `yasb.glucose_monitor.GlucoseMonitor`

`widgets/yasb/glucose_monitor.py` (class line 66); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `open_cgm` | 108 |  | **strip**: `shell_open(options.host)`: ShellExecute on a config-controlled string |

### `yasb.gpu.GpuWidget`

`widgets/yasb/gpu.py` (class line 18); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 42 |  |  |
| `toggle_menu` | 43 |  |  |

### `yasb.grouper.GrouperWidget`

`widgets/yasb/grouper.py` (class line 15); cb: no; kb: yes.

No `callbacks` option; `keybindings` only.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_collapse` | 61 |  |  |

### `yasb.home.HomeWidget`

`widgets/yasb/home.py` (class line 17); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_menu` | 27 |  | **indirect**: menu that runs configured commands, opens paths/URIs, power actions |

### `yasb.language.LanguageWidget`

`widgets/yasb/language.py` (class line 40); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 56 |  |  |
| `update_label` | 57 |  |  |
| `toggle_menu` | 58 |  | **indirect**: menu; switches layout, opens Settings |

### `yasb.launchpad.LaunchpadWidget`

`widgets/yasb/launchpad.py` (class line 836); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_launchpad` | 872 |  | **indirect**: launcher; opens apps, paths and URLs, also elevated |

### `yasb.libre_monitor.LibreHardwareMonitorWidget`

`widgets/yasb/libre_monitor.py` (class line 15); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 29 |  |  |
| `update_label` | 30 |  |  |
| `toggle_menu` | 31 |  |  |

### `yasb.media.MediaWidget`

`widgets/yasb/media.py` (class line 65); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_media_menu` | 173 |  | **indirect**: popup; clicking artwork or source opens the media app |
| `toggle_play_pause` | 175 | only if `controls_only` is false (media.py:174) | **state**: play/pause of the current media session |
| `toggle_label` | 176 | only if `controls_only` is false (media.py:174) |  |
| `open_media_source` | 179 |  | **strip**: activates or launches the media app (`activate_app_by_aumid`) |

### `yasb.media_lite.MediaWidget`

`widgets/yasb/media_lite.py` (class line 52); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_media_menu` | 142 |  | **indirect**: popup; clicking artwork or source opens the media app |
| `toggle_play_pause` | 143 |  | **state**: play/pause of the current media session |
| `open_media_source` | 144 |  | **strip**: activates or launches the media app (`activate_app_by_aumid`) |

### `yasb.memory.MemoryWidget`

`widgets/yasb/memory.py` (class line 18); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 36 |  |  |
| `toggle_menu` | 37 |  |  |

### `yasb.microphone.MicrophoneWidget`

`widgets/yasb/microphone.py` (class line 22); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 41 |  |  |
| `toggle_mute` | 42 |  | **state**: mutes/unmutes the microphone |
| `toggle_mic_menu` | 43 |  |  |

### `yasb.notes.NotesWidget`

`widgets/yasb/notes.py` (class line 35); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 81 |  |  |
| `toggle_menu` | 82 |  |  |
| `update_label` | 83 |  |  |

### `yasb.notifications.NotificationsWidget`

`widgets/yasb/notifications.py` (class line 52); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 91 |  |  |
| `toggle_menu` | 92 |  | **indirect**: menu; entries activate apps / open notification settings via `shell_open` |
| `toggle_notification` | 93 |  | **state**: synthesizes Win+N (Win+A on Windows 10) |
| `clear_notifications` | 94 |  | **strip**: deletes all Windows notifications |

### `yasb.obs.ObsWidget`

`widgets/yasb/obs.py` (class line 16); cb: no; kb: yes.

No `callbacks` option; verbs are reachable only through `keybindings`. Left-clicking the widget icons controls OBS directly in code (obs.py `_on_left_click`), independent of verbs.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_record` | 152 |  | **strip**: controls OBS recording |
| `start_record` | 153 |  | **strip**: controls OBS: starts recording |
| `stop_record` | 154 |  | **strip**: controls OBS: stops recording |
| `pause_record` | 155 |  | **strip**: controls OBS: pauses recording |
| `resume_record` | 156 |  | **strip**: controls OBS: resumes recording |
| `toggle_record_pause` | 157 |  | **strip**: controls OBS: pauses/resumes recording |
| `toggle_virtual_cam` | 158 |  | **strip**: controls OBS: toggles the virtual camera |
| `toggle_studio_mode` | 159 |  | **strip**: controls OBS: toggles studio mode |
| `toggle_stream` | 160 |  | **strip**: controls OBS: starts/stops the live stream |
| `start_stream` | 161 |  | **strip**: controls OBS: starts the live stream |
| `stop_stream` | 162 |  | **strip**: controls OBS: stops the live stream |

### `yasb.open_meteo.OpenMeteoWidget`

`widgets/yasb/open_meteo.py` (class line 45); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 88 |  |  |
| `toggle_card` | 89 |  |  |
| `update_label` | 90 | optional `update_class` |  |

### `yasb.pomodoro.PomodoroWidget`

`widgets/yasb/pomodoro.py` (class line 36); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_timer` | 70 |  |  |
| `reset_timer` | 71 |  |  |
| `toggle_label` | 72 |  |  |
| `toggle_menu` | 73 |  |  |

### `yasb.power_menu.PowerMenuWidget`

`widgets/yasb/power_menu.py` (class line 135); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_power_menu` | 146 |  | **indirect**: overlay with shutdown, restart, sleep, sign out |

### `yasb.power_plan.PowerPlanWidget`

`widgets/yasb/power_plan.py` (class line 15); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_menu` | 35 |  | **indirect**: menu that switches the power plan |
| `toggle_label` | 36 |  |  |

### `yasb.quick_launch.QuickLaunchWidget`

`widgets/yasb/quick_launch.py` (class line 475); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_quick_launch` | 518 |  | **indirect**: launcher; providers run commands, kill processes, open URLs |

### `yasb.recycle_bin.RecycleBinWidget`

`widgets/yasb/recycle_bin.py` (class line 12); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 31 |  |  |
| `empty_bin` | 32 |  | **strip**: permanently empties the Recycle Bin; confirmation only if `show_confirmation` |
| `open_bin` | 33 |  | **strip**: `os.startfile` on the Recycle Bin shell folder (opens Explorer) |

### `yasb.server_monitor.ServerMonitor`

`widgets/yasb/server_monitor.py` (class line 20); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 39 |  |  |
| `toggle_menu` | 40 |  | **indirect**: menu; opens server URLs |

### `yasb.systray.SystrayWidget`

`widgets/yasb/systray.py` (class line 78); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `yasb.taskbar.TaskbarWidget`

`widgets/yasb/taskbar.py` (class line 498); cb: yes; kb: yes.

`toggle_window`, `close_app`, `context_menu` act on whatever widget is under the cursor, including when fired by a hotkey.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_window` | 556 |  | **strip**: foregrounds, restores or minimizes the window under the cursor (and calls the pinned-app launcher for a placeholder, unreachable here because `_perform_action` requires a real window) |
| `close_app` | 557 |  | **strip**: closes the window under the cursor (`close_application`) |
| `context_menu` | 558 |  | **indirect**: context menu for the window under the cursor (close, pin, launch) |

### `yasb.todo.TodoWidget`

`widgets/yasb/todo.py` (class line 61); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 89 |  |  |
| `toggle_menu` | 90 |  |  |

### `yasb.traffic.TrafficWidget`

`widgets/yasb/traffic.py` (class line 17); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 69 |  |  |
| `update_label` | 70 |  |  |
| `toggle_menu` | 71 |  |  |
| `reset_data` | 72 |  | **strip**: deletes the accumulated traffic statistics for the interface |

### `yasb.update_check.UpdateCheckWidget`

`widgets/yasb/update_check.py` (class line 17); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `yasb.volume.VolumeWidget`

`widgets/yasb/volume.py` (class line 27); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 57 |  |  |
| `update_label` | 58 |  |  |
| `toggle_mute` | 59 |  | **state**: mutes/unmutes system audio |
| `toggle_volume_menu` | 60 |  |  |

### `yasb.vscode.VSCodeWidget`

`widgets/yasb/vscode.py` (class line 19); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 39 |  |  |
| `toggle_menu` | 40 |  | **indirect**: menu; launches VS Code on a recent folder |

### `yasb.wallpapers.WallpapersWidget`

`widgets/yasb/wallpapers.py` (class line 12); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_gallery` | 36 |  | **indirect**: gallery; picking an image changes the wallpaper and runs `run_after` |
| `change_wallpaper` | 37 | optional `image_path` | **strip**: changes the desktop wallpaper, then runs every `run_after` command with `shell=True` (services/wallpapers/manager.py:162-175). Takes an optional path argument |

### `yasb.weather.WeatherWidget`

`widgets/yasb/weather.py` (class line 28); cb: yes; kb: yes.

Without key/location the widget also never assigns its callbacks.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 77 | only if API key and location are set (early return, weather.py:39-42) |  |
| `toggle_card` | 78 | only if API key and location are set (early return, weather.py:39-42) |  |
| `update_label` | 79 | only if API key and location are set (early return, weather.py:39-42); optional `update_class` |  |

### `yasb.whkd.WhkdWidget`

`widgets/yasb/whkd.py` (class line 262); cb: no; kb: yes.

No `callbacks` option; left click is hard-coded to `open_popup` (whkd.py:274).

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `open_popup` | 273 |  | **indirect**: dialog showing `whkdrc`, with a button that opens the file |

### `yasb.wifi.WifiWidget`

`widgets/yasb/wifi.py` (class line 19); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_label` | 46 |  |  |
| `toggle_menu` | 47 |  | **indirect**: menu; connects networks, opens Settings with `os.startfile` |

### `yasb.window_controls.WindowControlsWidget`

`widgets/yasb/window_controls.py` (class line 179); cb: no; kb: no. No config path reaches any verb (schema has neither key).

Base verbs only.

### `yasb.window_switcher.WindowSwitcherWidget`

`widgets/yasb/window_switcher.py` (class line 61); cb: yes; kb: yes.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `toggle_window_switcher` | 71 |  | **indirect**: switcher that activates and closes windows |

### `yasb.windows_desktops.WorkspaceWidget`

`widgets/yasb/windows_desktops.py` (class line 302); cb: yes; kb: yes.

Clicks on a desktop button run `on_left` through `_run_callback` with `clicked_button` set (windows_desktops.py:358-361). From a hotkey `clicked_button` is unset, so `activate_workspace`, `toggle_context_menu`, `move_window_here` and `delete_workspace` do nothing; `rename_desktop` uses the current desktop.

| Verb | Line | Condition / arguments | Risk |
| :- | :- | :- | :- |
| `activate_workspace` | 324 |  | **state**: switches to the clicked virtual desktop |
| `toggle_context_menu` | 325 |  | **indirect**: menu with Rename, Delete, Create desktop, window actions |
| `move_window_here` | 326 |  | **strip**: moves the foreground window to the clicked desktop |
| `delete_workspace` | 327 |  | **strip**: deletes the clicked virtual desktop |
| `create_desktop` | 328 |  | **state**: creates a virtual desktop |
| `rename_desktop` | 329 |  | **state**: rename dialog for the clicked or current desktop |
| `switch_desktop` | 330 | requires `number` | **state**: switches virtual desktop |
| `move_window_to` | 331 | requires `number` | **strip**: `move_window_to N`: moves the foreground window to desktop N |
| `delete_desktop` | 332 | optional `number` | **strip**: `delete_desktop [N]`: deletes desktop N, or the current one without an argument |
| `next_desktop` | 333 |  | **state**: switches virtual desktop |
| `prev_desktop` | 334 |  | **state**: switches virtual desktop |

## Hotkeys

- `keybindings[].action` goes through the same `_run_callback` as mouse callbacks, on every widget: `HotkeyListener` -> `HotkeyDispatcher` -> event `handle_widget_hotkey` -> `BaseWidget._handle_hotkey_event` (widgets/base.py:84-101). No widget overrides `_run_callback` or `_handle_hotkey_event`, so none treats hotkey actions differently. Only the parsed verb set differs per widget, plus the cursor/clicked-button effects noted under `taskbar` and `windows_desktops`.
- No other caller of widget verbs was found (only mouse events, hotkeys, the widget timer and `windows_desktops` button clicks).
- `BarManager._collect_keybindings` (bar_manager.py:189-238) reads `options.keybindings` from the **raw** config dict, for widgets placed in an enabled bar (including grouper children, recursively). Hotkeys are registered with `RegisterHotKey` even if the widget then fails validation (e.g. a `keybindings` key on a type whose model lacks it: models use `extra="forbid"`); the key is then taken system-wide but nothing receives it.
- Duplicate `keys` across widgets: the later one wins (compared as lowercased strings, so `ctrl+shift+a` and `shift+ctrl+a` are not seen as the same; the second registration then fails).
- `screen` (`active` default, `cursor`, `primary`) picks the screen; the widget acts only if its `screen_name` equals it. Grouper children get `screen_name` in the grouper's `showEvent` (grouper.py:136-145). The one-handler-per-widget-per-screen guard (`hotkey_enabled`) is applied to top-level bar widgets only, so a grouped widget in two groupers could fire twice.
- `parse_hotkey` (utils/win32/hotkeys.py:94-145): modifiers `win|windows|super|meta`, `alt`, `ctrl|control`, `shift`; exactly one other key. No modifier is required, so a pack can register a bare letter or `space` system-wide.

## Other findings

- `change_wallpaper <path>` accepts any path from the config, including UNC paths, and the path is substituted into `run_after` shell commands as `"{image}"`. Only the outer quotes of a token are stripped, so embedded quotes survive into the command line. Suggestion: the validator should allow arguments only where a verb needs them (`switch_desktop`, `move_window_to`, `delete_desktop` with an integer) and treat any other argument as a violation.
- Spec 004 L4-012 names `exec`, `exec_custom`, `open_media_source`, `open_cgm`, `empty_bin`, `close_app`, `delete_*`, `move_window_*`, OBS verbs and unknown verbs. By the criteria of this research it misses: `open_bin`, `move_window_here` (covered by `move_window_*`), `toggle_window`, `change_wallpaper`, `reload_cava`, codex `refresh`, `clear_notifications`, `reset_data`, and the `komorebi.active_layout` layout and `toggle_*` verbs (they start `komorebic`). The komorebi verbs are defaults of that widget (`next_layout`, `toggle_monocle`, `prev_layout`), and `change_wallpaper`, `open_bin`, `open_cgm` are schema defaults too, so **omitted keys re-enable them**: stripping must write an explicit `do_nothing`.
- Other schema defaults that reach "indirect" UI: `toggle_menu` on many widgets, `toggle_gallery`, `toggle_launchpad`, `toggle_quick_launch`, `toggle_power_menu`, `context_menu` (taskbar), `toggle_window` (taskbar, strip). Removing a `callbacks` block restores these defaults.
- Verbs are per class: the same name can differ in risk (`refresh`, `toggle_menu`, `toggle_timer`, `context_menu`, `toggle_mute`). `clock` `context_menu` is an information/alarm menu; `taskbar` `context_menu` can close windows. The validator should key risk on (type, verb).
- `clock` `timer_tick` and `custom` `exec_custom` are also set as `callback_timer` internally (not configurable), as is `update_label` on some widgets.
- `komorebi.workspaces`, `komorebi.stack`, `glazewm.workspaces`, `glazewm.tiling_direction`, `applications`, `systray`, `window_controls`, `update_check` register no verbs of their own and expose neither `callbacks` nor `keybindings`; their clicks are handled in their own code (they can still switch workspaces, launch apps, close windows, run updates). `applications` runs configured commands on click (applications.py:75).
- `media`, `brightness`, `volume`, `microphone`, `windows_desktops`, komorebi and glazewm workspace widgets override `wheelEvent`; scrolling does not go through verbs.

## Not verified

- Nothing was run; behaviour is from source reading.
- Popup and menu contents (the "indirect" labels) were judged from the handlers and a search for process/URL calls, not from a full audit of each popup. Popups not labelled (cpu, gpu, memory, libre monitor, notes, todo, pomodoro, traffic, volume, microphone, brightness, weather and Open-Meteo cards, clock calendar, claude/codex/copilot usage) were not audited line by line; notes and todo popups can delete their own entries.
- Whether `.+?` tokenization or YAML parsing lets a newline or other whitespace change the verb beyond the cases above was not tested.
