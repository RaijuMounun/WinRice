---
title: YASB config, theme and setup reference (for WinRice pack format and safety validator)
date: 2026-12-02
question: Everything a YASB (amnweb/yasb) theme or setup can contain, with every field that can execute code, open URLs, load remote resources or touch files, plus install/uninstall/residue facts.
confidence: high for YASB 2.x (read from source at the v2.0.9 tag); medium for YASB 3.x (pre-release, docs and a few source files read, widgets are QML and were not audited one by one)
---

# YASB config, theme and setup reference

## 0. Version read (READ THIS FIRST)

There are now **two incompatible YASB generations**. The distinction decides WinRice's pack format.

| Item | Value |
|---|---|
| Current stable release | **v2.0.9**, tag commit `b3202da613d1a50e31ecb22d2224f327bf5643b1`, published 2026-11-27. This is what `winget install AmN.yasb`, Scoop `extras/yasb` and the stable MSI deliver (Scoop manifest = 2.0.9, winget-pkgs has folders up to 2.0.9). Source cloned and read at this tag. |
| 2.x status | v2.0.9 release notes: "YASB 2.x is moving to LTS ... maintenance mode ... only security fixes and critical bug fixes, with no new features." Starting with 2.0.9 a 2.x install will never auto-update to 3.0 or later. |
| Next generation | **YASB 3.0.0 Dev**, rolling pre-release `dev` tag, build `6475c963` (2026-12-02), plus a `preview` tag (2.0.8 Preview, 2026-10-25, stale). `main` branch HEAD at `6475c963ae...` is the 3.0 code. There is **no stable 3.0 yet**. |
| 3.x vs 2.x | Release notes: "YASB 3 is a full rewrite, and 2.x configs and themes don't carry over." The 3.x Installation doc warns that "YASB 3 can't read a `config.yaml` from YASB 2". 3.x widgets, themes and layouts are **QML files**, and `config.yaml` has no `widgets:` block. |
| Theme gallery repo | `amnweb/yasb-themes` at `9fca4ba27148e6b8f5db9a9323262ee4feed0b5a` (2026-11-30), 72 themes. Its CONTRIBUTING says themes are checked against "the latest YASB release" daily, so the gallery is 2.x-format. |
| Caveat on `schema.json` | The repo-root `schema.json` on `main` still describes the **2.x** config shape (top-level keys `watch_config`, `watch_stylesheet`, `widgets`, ...), although `main`'s code is 3.0. The `# yaml-language-server: $schema=https://raw.githubusercontent.com/amnweb/yasb/main/schema.json` line in the user's own config therefore points at a file that is not guaranteed to track either generation. Use the `v2.0.9` tag's `schema.json` for 2.x. |

Unless stated otherwise, **everything below is v2.0.9 (2.x) and was verified in source**. Section 10 summarizes 3.x differences.

User's own config compared (`C:\Users\Eren\.dotfiles\windows-rice\yasb\config.template.yaml`, 571 lines, and `styles.css`, 1745 lines): it is a 2.x config (uses `yasb.custom.CustomWidget`, `style: "adaptive"`, `system_colors: true`, `windows_app_bar`). It contains exactly the risky constructs this document maps: `callbacks.on_left: "exec start_menu"`, `exec cmd /c wscript.exe %RICE_HOME%\scripts\weather_ui.vbs`, `exec_options.run_cmd: "powershell.exe -ExecutionPolicy Bypass ... -File \"$env:RICE_HOME\\scripts\\weather.ps1\""`, a wallpapers `image_path` with a `__HOME__` placeholder, `keybindings`, and `@import "yasb_colors.css";` in styles.css. None of those are declarative, so a "pure appearance" pack cannot reproduce this particular user's weather widget.

---

## 1. File layout, discovery, paths

### 2.x (v2.0.9)

- **Config dir**: `%USERPROFILE%\.config\yasb` by default; env var **`YASB_CONFIG_HOME`** overrides it. Source: `src/settings.py`: `DEFAULT_CONFIG_DIRECTORY = os.getenv("YASB_CONFIG_HOME") or os.path.join(os.path.expanduser("~"), ".config", "yasb")`. It is read once at import time (changing the env var needs a YASB restart).
- **Fixed filenames** (`settings.py`): `config.yaml` (docs also say `config` works but the code only opens `config.yaml`), `styles.css`, `yasb.log`. Both files must exist or YASB exits (`get_config_and_stylesheet` -> `sys.exit(1)` when config invalid/stylesheet empty/no bars). If neither exists, `is_first_run()` triggers the Setup Wizard.
- **Other files in the config dir** (all created by YASB at runtime or by the user): `.env`, `yasb_colors.css` (generated when `system_colors: true`), `yasb.log` and rotated `yasb.log.1..5` (1 MiB each), `notes.json`, `todo.json`, `alarms.json` (clock), `launchpad\apps.json` and `launchpad\icons`, `dumps\` (crash dumps), `config.yaml.bak` (from `yasbc migrate-config`), `config.yaml.backup` and `styles.css.backup` (written by the Themes Manager "Backup config" button, not automatically per install).
- **Assets**: there is **no assets mechanism in the config schema**. There is no `assets:` key, no theme manifest and no font loading. Assets are referenced only by:
  - CSS `url(...)` (see section 6); relative paths are rewritten to absolute, relative to the folder holding `styles.css` (`CSSProcessor._resolve_urls`). Absolute paths, `data:`, `file:`, `http:`, `https:`, `qrc:` are left untouched.
  - Config string fields that are file paths (list in section 4): `applications.app_list[].icon` (used only if `os.path.isfile`, else rendered as text glyph), `wallpapers.image_path` (a **folder** or list of folders, not a file), `notes/todo.data_path`, `home.menu_list[].path`, etc. These are taken literally (`os.path.expanduser` only in some). There is **no relative-path resolution against the config dir** for them in 2.x; relative paths resolve against the process working directory (unverified for each widget). `__HOME__` seen in the user's template is the user's own template placeholder, not a YASB feature.
  - `@import "x.css";` (relative to the importing file's folder; see section 6).
- **Fonts**: not shipped with themes. YASB never loads font files from the config dir. The Setup Wizard downloads and installs JetBrains Mono Nerd Font and Segoe Fluent Icons (section 7/8).
- **Env expansion**: `$env:NAME` (case-insensitive prefix, regex `\$env:([\w_]+)`) is expanded **recursively in every string of config.yaml before validation** (`core/config.py::parse_env`); unset becomes empty string. Not applied in styles.css. `%VAR%` is not expanded by YASB itself but is expanded by `cmd.exe` when a command string goes through a shell (`shell=True`).
- **`.env`**: `{config dir}\.env` is loaded with python-dotenv `load_dotenv(path)` at startup (`src/env.py`), i.e. it **injects arbitrary environment variables into the YASB process and all its children** (non-overriding: existing vars win). The docs show `QT_SCREEN_SCALE_FACTORS`, `QT_SCALE_FACTOR_ROUNDING_POLICY`, `YASB_FONT_ENGINE` (`native`|`gdi`|`freetype`, default `gdi`), API keys. WinRice should treat `.env` as out of pack scope.

### 3.x (dev)

`%USERPROFILE%\.config\yasb` (same `YASB_CONFIG_HOME` override) with `config.yaml`, `.env`, `layouts\*.qml`, `themes\*.qml`, `widgets\<Name>\<Name>.qml`, `yasb.log`. Names accepted by `layout:`/`theme:`: bare name, `author.name` addon id, or a relative path ending `.qml`. Details in section 10.

---

## 2. Config schema (2.x, `core/validation/config.py`, `bar.py`, `widgets/base_model.py`)

Validation is **pydantic v2 with `extra="forbid"`** everywhere (`CustomBaseModel`): unknown keys are errors, EXCEPT keys listed in the deprecation registry which are silently dropped with a warning (`core/validation/deprecation.py`). If config has errors at startup YASB exits; on hot-reload it keeps the old config and shows an alert.

### Top-level keys (`YasbConfig`)

| Key | Type / default | Notes |
|---|---|---|
| `watch_config` | bool `true` | hot-reload toggle |
| `watch_stylesheet` | bool `true` | hot-reload toggle |
| `debug` | bool `false` | verbose logging |
| `update_check` | bool `true` | network: checks GitHub for new YASB release, only if installed |
| `show_systray` | bool `true` | YASB's own tray icon |
| `system_colors` | bool `false` | writes `yasb_colors.css` into config dir, keeps it updated on accent change |
| `tooltip` | `{offset:int=5, blur_effect:{enabled,dark_mode,round_corners,round_corners_type(normal/small),border_color}}` | appearance |
| `komorebi` | `{start_command, stop_command, reload_command}` (all `str|None`) | **COMMAND-CAPABLE**: run via `subprocess.run(command, shell=True)` from the tray menu (`core/tray.py::_run_wm_command`). Submenu only appears if Komorebi is installed and a command is set. |
| `glazewm` | same three keys | **COMMAND-CAPABLE**, same path |
| `bars` | `dict[str, BarConfig]`, default one bar `yasb-bar` | arbitrary bar names |
| `widgets` | `dict[str, str | dict]` | widget instances keyed by your own name; each value `{type: "<module>.<Class>", options: {...}}` |

Deprecated/removed, silently stripped (do not treat as valid): global `container_padding`, `label_shadow`, `container_shadow`, `btn_shadow`, `app_title_shadow`, `app_icon_shadow`, `unpinned_shadow`, `pinned_shadow`, `unpinned_vis_btn_shadow`, `animation` (global, widget-level); scoped e.g. `BarBlurEffect.acrylic`, `BarAlignment.center`, many `distance`->`offset_top`, `YasbConfig.env_file`, `GalleryConfig.*` legacy keys, `VolumeConfig.volume_icons` -> `icons`, etc.

### Bar (`BarConfig`), key = bar name under `bars`

| Key | Default |
|---|---|
| `enabled` | true |
| `screens` | `["*"]`. `"*"` = every screen no other bar names; `"**"` = all screens including ones other bars name; `"primary"`; or monitor name as printed by `yasbc monitor-information` (e.g. `DELL P2419H (1)`). Multi-monitor = several bars with different `screens`. |
| `class_name` | `"yasb-bar"` (CSS class of the bar) |
| `style` | `"bar"` or `"adaptive"`; `style_adaptive_exclude: list[str]` (widget instance names) |
| `context_menu` | true (right-click menu on bar, includes "Take Screenshot") |
| `alignment` | `{position: top|bottom, align: left|center|right}` |
| `blur_effect` | `{enabled,dark_mode,round_corners,round_corners_type,border_color("System")}` |
| `animation` | `{enabled:true, duration:500, type: slide|fade}` |
| `window_flags` | `{always_on_top, windows_app_bar, hide_on_fullscreen, hide_on_maximized, auto_hide}` (all false). `windows_app_bar` registers an AppBar (reserves screen space) for the process lifetime. |
| `dimensions` | `{width: int|"N%"|"auto" = "100%", height:int=30}` |
| `padding` | `{top,left,bottom,right}` ints |
| `widgets` | `{left:[names], center:[names], right:[names]}`; names refer to keys of top-level `widgets` |
| `layouts` | `{left|center|right: {alignment, stretch}}` |

### Widget entry
`widgets.<name> = {type: "yasb.clock.ClockWidget", options: {...}}`. At build time `WidgetBuilder` does `import_module("core.widgets." + module)` then `getattr(module, Class)`; only modules under `core.widgets.*` can be reached, and each widget's pydantic `validation_schema` validates `options` (`extra=forbid`). There is **no plugin/script loading in 2.x** (verified: the only `import_module` calls are the widget builder, deprecation tool, schema exporter, themes manager schema lookup, and `clock.py` importing `holidays`). 59 widget types exist (full list in section 3).

### Common option patterns (nearly every widget)
`label`, `label_alt` (strings with `{placeholders}` and `<span class="icon">glyph</span>` segments), `class_name`, `update_interval`, `tooltip`, `callbacks` (`on_left`, `on_middle`, `on_right`: plain `str`), `keybindings` (list of `{keys, action, screen}`), menu/popup blocks (`blur`, `round_corners`, `round_corners_type`, `border_color`, `alignment`, `direction`, `offset_top`, `offset_left`), `icons`, `progress_bar`, thresholds.

**Important validator fact: `callbacks.*` and `keybindings[].action` are free `str` in the schema** (`CallbacksConfig`: `on_left: str = "do_nothing"`). The JSON schema does not constrain the verb, so a schema-only validator cannot stop `exec ...`; WinRice must parse these strings itself.

---

## 3. Widgets (59 types) with safety class

Legend (class letters can combine): **A** pure appearance; **S** reads system info; **N** network access; **C** runs commands/processes (config-controlled or fixed); **U** opens URLs/apps/shell paths; **W** writes files/registry/system state.
All widgets inherit the generic `exec` callback and the keybinding path (section 4), so **every widget with `callbacks` or `keybindings` is at least C-capable** through those two keys. The table's class describes the widget's *own* behaviour. "cb" = has `callbacks` key; "kb" = has `keybindings` key (from `schema.json` v2.0.9).

| type string | Class | Command/URL/file/network-relevant options (exact key under `options`) | cb/kb |
|---|---|---|---|
| `yasb.custom.CustomWidget` | **C**,N (via cmd) | `exec_options.run_cmd`, `exec_options.use_shell` (default true), `exec_options.encoding`, `run_interval` (default 120000 ms), `run_once`; `label` is also `str.format`-ed with `data` | cb/kb |
| `yasb.applications.ApplicationsWidget` | **C**,U | `app_list[].launch` (shell=True, `split()`), `app_list[].icon` (file path read if exists) | no cb/ no kb |
| `yasb.home.HomeWidget` | **C**,U,S | `menu_list[].command` (+`args`,`shell`,`show_window`), `menu_list[].uri` (`os.startfile`), `menu_list[].path` (`os.startfile`); built-in items: winver, ms-settings:, taskmgr, power actions | cb/kb |
| `yasb.control_center.ControlCenterWidget` | **C**,S,W | `sections.quick_actions.actions[].command` (ShellExecute on first token, rest as args); built-ins toggle DND, dark mode, mute, mic mute, touch keyboard, **screenshot -> `%USERPROFILE%\Pictures\YASB_Screenshots`** | cb/kb |
| `yasb.wallpapers.WallpapersWidget` | **C**,W,S | `run_after[]` (shell=True, `{image}` substituted with quoted path), `image_path` (folder(s) scanned), `change_automatically`, `update_interval`; **sets the real Windows desktop wallpaper** (IDesktopWallpaper COM) | cb/kb |
| `yasb.power_menu.PowerMenuWidget` | **C** (fixed, destructive), S | `buttons.{lock,signout,sleep,restart,shutdown,cancel,hibernate,force_shutdown,force_restart}` are `list[str]` (label/icon text; commands are hardcoded: `shutdown /s /hybrid /t 0`, `shutdown /r /t 0`, `shutdown /l`, `shutdown /h`, `rundll32 user32.dll,LockWorkStation`); `show_user` reads account picture | cb/kb |
| `yasb.quick_launch.QuickLaunchWidget` | **C**,U,N,S,W | `providers.web_search.custom_engines[].url`, `providers.web_search.engine`, `providers.binance.domain` (+`open_url`), `providers.github_notifications.token`, `providers.ssh.ssh_config_path` (UI can **append/write** the SSH config), `providers.vscode.state_storage_path`, `providers.bookmarks.{browser,profile}`, `providers.system_commands` (shutdown etc.), `providers.kill_process`, `providers.file_search.backend`, `providers.clipboard_history`, `providers.snippets` (types text), `providers.wsl`, `providers.windows_terminal`, `providers.ip_info` (ip-api.com), `providers.currency` (ecb.europa.eu), `providers.hacker_news` (hnrss.org). Writes `%LOCALAPPDATA%\YASB\quick_launch_*.json`. Most providers default `enabled: false`; `apps`, `snippets`, `color` default true. | cb/kb |
| `yasb.vscode.VSCodeWidget` | **C**,S | `cli_command` (default `code`, run `shell=True` with a path arg), `state_storage_path` (reads VS Code `state.vscdb`) | cb/kb |
| `yasb.launchpad.LaunchpadWidget` | **C**,U,W | launches apps (incl. `runas`), user-managed app list stored in `config dir\launchpad\apps.json` | cb/kb |
| `yasb.taskbar.TaskbarWidget` | S,**C** (launches pinned apps), W | pins in `%LOCALAPPDATA%\YASB\taskbar_pinned.json`; `close_app`/`toggle_window` callbacks act on windows | cb/kb |
| `yasb.update_check.UpdateCheckWidget` | S,N,**C** (user-triggered, internal) | `windows_update`, `winget_update`, `scoop_update` blocks (`enabled` default false; `exclude[]` package ids); click runs `winget upgrade ...` / scoop in a spawned PowerShell | no cb/ no kb |
| `komorebi.control.KomorebiControlWidget` | **C** | `config_path` (**interpolated unquoted into a shell command string**: `--config={config_path}`), `run_ahk`, `run_whkd`, `run_masir` | cb/kb |
| `komorebi.workspaces.WorkspaceWidget`, `komorebi.active_layout.ActiveLayoutWidget`, `komorebi.stack.StackWidget` | S,**C** (komorebic with fixed args) | `app_icons`, `layouts[]`, `layout_icons` | cb only on active_layout |
| `glazewm.workspaces.GlazewmWorkspacesWidget`, `glazewm.binding_mode.GlazewmBindingModeWidget`, `glazewm.tiling_direction.GlazewmTilingDirectionWidget` | S,N (websocket), controls WM | `glazewm_server_uri` (default `ws://localhost:6123`; any URI accepted) | cb only on binding_mode |
| `yasb.cava.CavaWidget` | **C**,W,S | spawns `cava` process, writes `%LOCALAPPDATA%\YASB\yasb_cava_config_<id>`; `source` | cb/kb |
| `yasb.audio_visualizer.AudioVisualizerWidget` | S (captures system audio loopback) | `source` | cb/kb |
| `yasb.codex_usage.CodexUsageWidget` | **C**,N,S,W | `codex_path` (**executable spawned**, expands `~` and `%VAR%`), reads `~/.codex`, writes cache | cb/kb |
| `yasb.claude_usage.ClaudeUsageWidget` | N,S(secret),W | reads `%CLAUDE_CONFIG_DIR% or ~/.claude\.credentials.json` OAuth `accessToken`, calls `https://api.anthropic.com/api/oauth/usage` and `https://status.claude.com/api/v2/status.json`; caches in `%LOCALAPPDATA%\YASB` | cb/kb |
| `yasb.copilot.CopilotWidget` | N,W | `token`; `https://api.github.com`; token file `%LOCALAPPDATA%\YASB\github_copilot_token` (plaintext) | cb/kb |
| `yasb.github.GithubWidget` | N,U,W | `token`; `https://api.github.com/graphql`/`notifications`; device-flow opens `https://github.com/login/device`; token file `%LOCALAPPDATA%\YASB\github_token` (plaintext); notification clicks `QDesktopServices.openUrl` | no cb/kb |
| `yasb.weather.WeatherWidget` | N | `api_key`, `location`; plain `http://api.weatherapi.com/v1/forecast.json` (API key in URL, cleartext) | cb/kb |
| `yasb.open_meteo.OpenMeteoWidget` | N,W | `api.open-meteo.com`, `geocoding-api.open-meteo.com`; location cache file in `%LOCALAPPDATA%\YASB` | cb/kb |
| `yasb.server_monitor.ServerMonitor` | N,U | `servers[].url` (HTTP(S) requests to arbitrary hosts incl. LAN), `ssl_check`, `ssl_verify` (can disable TLS verification), `desktop_notifications`; opens url via `QDesktopServices.openUrl` | cb/kb |
| `yasb.glucose_monitor.GlucoseMonitor` | N,U | `host`, `secret`, `secret_env_name`; `open_cgm` callback runs `shell_open(host)` (ShellExecute on an arbitrary string) | cb/kb |
| `yasb.libre_monitor.LibreHardwareMonitorWidget` | N | `server_host`, `server_port`, `server_username`, `server_password` | cb/kb |
| `yasb.obs.ObsWidget` | N | `connection.host`, `connection.port`, `connection.password`; callbacks can start/stop recording and stream | kb only (callbacks are internal) |
| `yasb.wifi.WifiWidget`, `yasb.bluetooth.BluetoothWidget`, `yasb.disk.DiskWidget` | S,U | open `ms-settings:`/drive via `os.startfile` | cb/kb |
| `yasb.recycle_bin.RecycleBinWidget` | S,**W** (`empty_bin`), U | `show_confirmation` | cb/kb |
| `yasb.notes.NotesWidget`, `yasb.todo.TodoWidget` | **W** | `data_path` (arbitrary file read/write; default `config dir\notes.json` / `todo.json`) | cb/kb |
| `yasb.clock.ClockWidget` | S,W | `timezones[]`, `locale`, `calendar`; alarms persisted to `config dir\alarms.json`; plays sound with `winsound`; imports `holidays` lib | cb/kb |
| `yasb.media.MediaWidget`, `yasb.media_lite.MediaWidget` | S (SMTC), controls playback, U (`open_media_source`) | thumbnails/menus | cb/kb |
| `yasb.notifications.NotificationsWidget` | S (reads other apps' Windows notifications; privacy-sensitive) | `menu`, `icons` | cb/kb |
| `yasb.systray.SystrayWidget` | S, system-level | `use_hook` (default true): since v2.0.0 uses `SetWindowsHookEx` injection of a DLL into the real tray host; `hide_icons[]`, state in `%LOCALAPPDATA%\YASB\systray_state_*.json` | no cb/kb |
| `yasb.volume.VolumeWidget`, `yasb.microphone.MicrophoneWidget`, `yasb.brightness.BrightnessWidget`, `yasb.dnd.DndWidget`, `yasb.power_plan.PowerPlanWidget` | S + changes system state | scroll/menu change volume, mute, brightness (`auto_light*`), DND, power plan | cb (kb on some) |
| `yasb.traffic.TrafficWidget` | S,W | `interface`; usage data file in `%LOCALAPPDATA%\YASB` | cb/kb |
| `yasb.whkd.WhkdWidget` | S,U | reads `~\.config\whkdrc`, opens it (`os.startfile`) | kb only |
| `yasb.windows_desktops.WorkspaceWidget` | S, manipulates virtual desktops | `label_workspace_*` | cb/kb |
| `yasb.window_switcher.WindowSwitcherWidget`, `yasb.window_controls.WindowControlsWidget`, `yasb.active_window.ActiveWindowWidget` | S, window manipulation | `rewrite[]` (regex label rewrite), `ignore_window` | cb(kb) varies |
| `yasb.battery.BatteryWidget`, `yasb.cpu.CpuWidget`, `yasb.gpu.GpuWidget`, `yasb.memory.MemoryWidget`, `yasb.language.LanguageWidget` | S (+A) | thresholds, `progress_bar`, `histogram_icons` | cb/kb |
| `yasb.pomodoro.PomodoroWidget` | A/S (timers, notifications, sound) | durations | cb/kb |
| `yasb.grouper.GrouperWidget` | A | `widgets[]` (names of other widget instances), `collapse_options` | kb only |

Notes on the table:
- Only `yasb.custom.CustomWidget`, `home`, `applications`, `control_center`, `wallpapers`, `quick_launch`, `vscode`, `codex_usage`, `komorebi.control`, root `komorebi`/`glazewm` and the generic callbacks/keybindings take **user-supplied command text**. The rest run fixed internal commands or none.
- Server-side-request-capable string fields (SSRF-style, to local network): `server_monitor.servers[].url`, `libre_monitor.server_host`, `obs.connection.host`, `glucose_monitor.host`, `glazewm_*.glazewm_server_uri`, `weather.location`.
- Secret-bearing fields (must never be in a shared pack): `weather.api_key`, `github.token`, `copilot.token`, `quick_launch.providers.github_notifications.token`, `glucose_monitor.secret`, `libre_monitor.server_password`, `obs.connection.password`. Several default to `"env"` (read from environment via `.env`).

---

## 4. Command-capable and network-capable fields (2.x, exact key paths)

Key paths are relative to `widgets.<name>.options` unless they start with `<root>`.

| Key path | What it does | Risk |
|---|---|---|
| `callbacks.on_left` / `on_middle` / `on_right` (any widget that has `callbacks`) | String `"<verb> [args]"`. Parser (`BaseWidget._run_callback`): if a space is present, splits with regex `".+?"|[^ ]+`, strips quotes, first token = verb. Verbs are per widget (list below). Built-in verbs on **every** widget: `default`, `do_nothing`, **`exec`**. | **Critical** when verb is `exec` |
| verb `exec <cmd> [args...]` | `BaseWidget._cb_execute_subprocess`: if `<cmd>` is one of `quick_settings`, `notification_center`, `search`, `widget`, `start_menu`, `launcher` it **synthesizes keystrokes** via `keybd_event` (Win+A, Win+N, Win+S, Win+W, Win key, Alt+Space). Otherwise `subprocess.Popen([cmd, *args], shell=True)` -> `cmd.exe /c`, so `&`, `|`, `%VAR%`, `start https://...`, `powershell -Command` all work. On `CustomWidget` the override formats args with `str.format(data=...)` and uses `exec_options.use_shell` and `exec_options.encoding`. | **Critical**: arbitrary command, URL open, script run |
| `keybindings[].action` + `keybindings[].keys` + `keybindings[].screen` | Global hotkey via `RegisterHotKey`; on trigger `_handle_hotkey_event` calls `_run_callback(action)` - **the same parser, so `action: "exec ..."` is a command**. Not constrained by schema. Hotkeys are system-wide (modifier+one key), conflicts logged, last wins. | **Critical** (same as callbacks) + hotkey hijack |
| `exec_options.run_cmd` (CustomWidget) | `subprocess.Popen(cmd, shell=use_shell, stdout=PIPE, creationflags=CREATE_NO_WINDOW)` on a worker thread, **every `run_interval` ms (default 120000)**, or once with `run_once`; output parsed as JSON/string and `str.format`-ted into the label. Runs at widget construction (startup). | **Critical**: runs at load with no click |
| `exec_options.use_shell`, `exec_options.encoding` | shell on/off, output encoding | modifies the above |
| `run_after[]` (`wallpapers`) | After each wallpaper change: `subprocess.run(cmd.replace("{image}", '"'+path+'"'), shell=True)` | **Critical**; also triggered by timer when `change_automatically: true` |
| `app_list[].launch` (`applications`) | `Popen(data.split(), shell=True)` (unsplit if it contains `-new-tab/-new-window/-private-window`) on click | **Critical** |
| `menu_list[].command` / `.args` / `.shell` / `.show_window` (`home`) | `Popen(cmd, shell=shell, creationflags=...)` | **Critical** |
| `menu_list[].uri` (`home`) | `os.startfile(uri)` (any URL or shell/protocol URI, e.g. `ms-settings:`, `https:`, `shell:`) | High: opens URLs/apps |
| `menu_list[].path` (`home`) | `os.startfile(expanduser(path))` if it exists (opens/executes any file) | High |
| `sections.quick_actions.actions[].command` (`control_center`) | `ShellExecute(first token, rest as params)` | **Critical** |
| `cli_command` (`vscode`) | `Popen([cli_command, path], shell=True)` | High |
| `codex_path` (`codex_usage`) | executable spawned for the Codex app-server protocol | High |
| `config_path` (`komorebi.control`) | appended unquoted to a shell command `komorebic start --config=...` | High (injection) |
| `<root> komorebi.start_command` / `.stop_command` / `.reload_command` | `subprocess.run(cmd, shell=True)` from tray menu click | **Critical** |
| `<root> glazewm.start_command` / `.stop_command` / `.reload_command` | same | **Critical** |
| `servers[].url` (`server_monitor`) | outbound HTTP(S) requests every `update_interval` (default 300 s); opens url via `QDesktopServices.openUrl` on click | High (network, URL open, LAN probing) |
| `host` (`glucose_monitor`) | outbound requests; `open_cgm` -> `ShellExecute(host)` | High |
| `providers.web_search.custom_engines[].url` (`quick_launch`) | URL template opened in default browser on user action | Medium |
| `providers.ssh.ssh_config_path`, `providers.vscode.state_storage_path`, `data_path` (`notes`/`todo`) | arbitrary file path read/write (notes/todo write JSON there; ssh provider can append/rewrite an SSH config) | High (file write) |
| `image_path` (`wallpapers`), `app_list[].icon` (`applications`) | file system reads (folder scan / image decode) | Low-Medium (path disclosure, large decode) |
| `api_key`, `token`, `secret`, `*_password`, `connection.password` | secrets; sent to third-party hosts | Credential leakage |
| `<root> debug`, `watch_config`, `watch_stylesheet`, `update_check` | logging / reload / update-check network call | Low |
| `<root> system_colors: true` | makes YASB write `yasb_colors.css` in the config dir | Low (file write, expected) |
| `$env:NAME` anywhere in config.yaml | replaced with env value before validation; can inject `PATH`-resolved names or leak env var values into commands/URLs | Medium-High as an obfuscation/exfiltration channel |
| `.env` (separate file) | sets process env vars | High if shipped in a pack |
| CSS `@import "<path>";` | reads any file path (relative to importing file or absolute) into the stylesheet | Medium: arbitrary file read into CSS parser (only useful for side channels; see section 6) |
| CSS `url(<path>)` | local image load by Qt; `http(s):`/`file:` left untouched (Qt stylesheet url() does not fetch http, **not verified**) | Low-Medium |
| label strings (`label`, `label_alt`, etc.) with `{placeholder}` | Python `str.format` on widget data; on `CustomWidget` also `tooltip_label`. Format-string attribute access limited to the data object (low impact), **not audited per widget** | Low |

Callback verbs by widget (from `register_callback` in source; all widgets additionally have `default`, `do_nothing`, `exec`):

- toggle_label: active_window, battery, bluetooth, brightness, claude_usage, clock, codex_usage, copilot, cpu, custom, disk, dnd, github, gpu, language, libre_monitor, media, memory, microphone, notes, notifications, open_meteo, pomodoro, power_plan, server_monitor, todo, traffic, volume, vscode, weather, wifi, glazewm.binding_mode
- toggle_menu / toggle_*_menu / toggle_card / toggle_calendar / toggle_gallery / toggle_popup / toggle_launchpad / toggle_quick_launch / toggle_power_menu / toggle_window_switcher / toggle_media_menu / toggle_mic_menu / toggle_volume_menu / toggle_brightness_menu / toggle_layout_menu / toggle_context_menu / toggle_group / toggle_collapse: popups
- update_label (many), refresh (claude_usage, codex_usage, copilot), exec_custom (custom), reload_cava (cava)
- clock: next_timezone, context_menu, timer_tick, toggle_timer, toggle_alarm
- brightness: toggle_level_next, toggle_level_prev
- media/media_lite: toggle_play_pause, open_media_source (opens an app); glucose_monitor: open_cgm (ShellExecute host)
- microphone/volume: toggle_mute; dnd: toggle_status, cycle_status
- notifications: toggle_notification, clear_notifications
- obs (not user-callback but hotkey-callable): toggle_record, start_record, stop_record, pause_record, resume_record, toggle_record_pause, toggle_virtual_cam, toggle_studio_mode, toggle_stream, start_stream, stop_stream
- pomodoro: toggle_timer, reset_timer; traffic: reset_data
- recycle_bin: empty_bin (**destructive**), open_bin
- taskbar: toggle_window, close_app, context_menu
- wallpapers: toggle_gallery, change_wallpaper
- windows_desktops: activate_workspace, toggle_context_menu, move_window_here, delete_workspace, create_desktop, rename_desktop, switch_desktop, move_window_to, delete_desktop, next_desktop, prev_desktop
- komorebi.active_layout: next_layout, prev_layout, flip_layout(_horizontal|_vertical), first_layout, toggle_tiling, toggle_float, toggle_monocle, toggle_maximize, toggle_pause, toggle_layout_menu
- glazewm.binding_mode: disable_binding_mode, next_binding_mode, prev_binding_mode
- whkd: open_popup; grouper: toggle_collapse
- Unknown verb: `self.callbacks[callback_type]` raises KeyError, caught and logged; nothing runs.

Safe verb allowlist for a validator = every verb above **except** `exec`, `exec_custom`, `open_media_source`, `open_cgm`, `empty_bin`, window/desktop mutation (`close_app`, `delete_*`, `move_window_*`) and OBS control verbs, depending on how strict WinRice wants to be.

---

## 5. Wallpapers widget (`yasb.wallpapers.WallpapersWidget`), complete

Options (`core/validation/widgets/yasb/wallpapers.py`, doc `docs/widgets/(Widget)-Wallpapers.md`):

| Key | Type / default / constraint |
|---|---|
| `label` | str `"{icon}"` |
| `image_path` | **required**, `str | list[str]`: folder(s) scanned for images (the gallery and random pick use the same scanner, `collect_image_files`) |
| `change_automatically` | bool false; when true a QTimer picks a **random** image (not the same twice) |
| `update_interval` | int seconds, **60 to 86400**, default 60 (only used when `change_automatically`) |
| `tooltip` | bool true |
| `run_after` | `list[str]` default `[]`; shell commands; `{image}` replaced with the quoted new path; stderr logged. **Command-capable.** |
| `engine.enabled` | bool false; transition animation drawn into the desktop wallpaper window (needs Windows "Animation effects" on) |
| `engine.animation` | `circle` (default) / `slide_top` / `diamond` / `split` |
| `gallery.type` | `default` / `magnified` / `strip` / `slide` |
| `gallery.image_width` | int 32-640, default 100 |
| `gallery.orientation` | `landscape` / `portrait` |
| `gallery.image_corner_radius` | int 0-50 |
| `gallery.accent_color` | str `"auto"` or hex |
| `keybindings[]` | `{keys, action: toggle_gallery, screen}` |
| `callbacks` | `on_left: toggle_gallery`, `on_middle: do_nothing`, `on_right: change_wallpaper`; verbs `toggle_gallery`, `change_wallpaper`, `do_nothing`, `exec <cmd>` |
| (removed legacy `gallery.*`) | `enabled, blur, image_per_page, gallery_columns, show_buttons, image_spacing, respect_work_area, horizontal_position, vertical_position, position_offset, lazy_load*, enable_cache` are deprecated and stripped |

Behaviour and residue facts:
- Setting a wallpaper calls `IDesktopWallpaper.SetWallpaper(monitor_id, abspath)` (COM). **This changes the user's Windows wallpaper persistently** (Windows copies to `%APPDATA%\Microsoft\Windows\Themes\TranscodedWallpaper` and stores the path in the registry). YASB never restores the previous wallpaper. WinRice should snapshot and restore wallpaper itself if it ever lets a pack trigger a change.
- The gallery is not CSS-styled (docs: `.wallpapers-gallery-*` selectors no longer do anything).
- Thumbnails cached in `%LOCALAPPDATA%\YASB\wallpaper_thumbnails` (docs: cache kept under 100 MB, entries older than 30 days removed; safe to delete).
- No remote wallpapers: only local folders. There is no wallpaper download feature. A pack that ships images has to put them in a folder and set `image_path` to that absolute folder; YASB has no relative-to-config-dir resolution for it (see section 1).
- pywal integration documented: `run_after: ["wal -s -t -e -q -n -i {image}"]` plus `@import "../../.cache/wal/colors.css";` in styles.css (appears in 1 of 72 gallery themes); not declarative.

---

## 6. Theming and CSS

- Stylesheet: `styles.css` in config dir. Engine is **Qt Style Sheets (QSS) behind a preprocessor and a custom animation engine**, not browser CSS. Docs: "YASB is written in Python using Qt framework and utilizes a custom CSS engine, so styling might be different from regular CSS3." (FAQ: "Basic CSS properties supported, no advanced CSS3 features".)
- Preprocessing order (`core/utils/css_processor.py`): strip `/* */` and `//` comments (note the `//.*` regexp also truncates `url(http://...)` lines) -> resolve `@import` (regex `@import\s+(?:url\(...\)|"...")\s*;`, path joined to importing file's folder, circular imports skipped, recursion allowed, absolute paths accepted) -> strip comments again -> extract `:root { --var: value; }` blocks and substitute `var(--name)` (max 10 resolve passes; only `:root`-defined variables, not scoped) -> convert `#RRGGBBAA` to Qt `#AARRGGBB` -> rewrite `-qproperty-x` to `qproperty-x` -> resolve relative `url()` to absolute.
- **Remote resources**: YASB's own code never fetches anything from CSS. `@import` only reads local files (`open()`); an `@import "http://..."` would be treated as a file path and fail (missing file, logged). `url()` with `http(s):`/`file:`/`qrc:`/`data:` is passed through unchanged to Qt; Qt stylesheet image loading uses local files/resources (remote fetch not expected, **not verified**). Of 72 gallery themes, only 2 use `url(...)` (both absolute `C:/Users/<author>/Pictures/Icons/*.png`, which break on any other machine) and 4 use `@import` (3x `yasb_colors.css`, 1x pywal path).
- **Colour variables / system colours**: `system_colors: true` makes YASB write `yasb_colors.css` into the config dir with `--yasb-accent`, `--yasb-accent-dark1/2/3`, `--yasb-accent-light1/2/3`, `--yasb-background`, `--yasb-foreground` and `-rgb` variants (source `core/utils/system_colors.py`, via WinRT `UISettings`, updated live on change). Used through `@import "yasb_colors.css";`. Important: this is an `@import` of a **generated** file; if `system_colors` is false the file is not generated and the import resolves to nothing (logged missing). Themes that use `--yasb-*` therefore **depend on config.yaml's `system_colors: true`**.
- OS dark mode: YASB adds class `.dark` to root, bar, context menus and tooltips (`.dark.yasb-bar`, `.dark.context-menu`, `.dark.tooltip`), read from `HKCU\...\Themes\Personalize\AppsUseLightTheme`.
- Selectors: `.yasb-bar` (or the bar's `class_name`), `.container-left/-center/-right`, `.widget`, `.<widget>-widget` (e.g. `.clock-widget`), `.widget-container`, `.label`, `.icon` (or `<span class="icon-1">`), `.context-menu` (+ `::item`, `::separator`, `::right-arrow`, `.menu-checkbox`), `.tooltip`, popups per widget (`.home-menu`, ...). Adaptive bar: `.yasb-bar.adaptive` with `-qproperty-railheight`, `-qproperty-islandradius`, `-qproperty-grouppadding`, `-qproperty-islands`, `-qproperty-edgeradius`, `-qproperty-borderwidth`, `-qproperty-bordercolor`.
- Extra properties beyond QSS: `opacity`, `box-shadow`, `text-shadow`, `cursor`, `linear-gradient()`, `radial-gradient()`, `conic-gradient()` (not animatable), `transition: <prop> <time> [delay] <easing>` (supports `ease-*`, `cubic-bezier()`, `steps()`), pseudo-classes `:hover :focus :active (window focus) :pressed :checked :clicked`. Engine: `qt-css-engine` (`Video-Nomad/qt-css-engine`, installed from git `@dev`, an unpinned dependency in `pyproject.toml`).
- **Animation limits and cost**: transitions cannot target sub-controls (`::item`, `::chunk`). The docs do not publish any performance numbers. What the source/docs show: animations are a CSS-engine feature that re-evaluates styles per frame; bar `animation.duration` default 500 ms; FAQ lists "Low `update_interval` values; too many real-time widgets" as high-CPU causes; `dimensions.width: "auto"` with live widgets "may lead to flickering or performance issues". No measured cost found (see Not verified).
- **Fonts**: only referenced by name in CSS (`font-family`). YASB has no font validation or fallback logic (grep: no `QFontDatabase` use for style checking; the `CSSProcessor` docstring mentions "checks for missing fonts" but no such code exists in v2.0.9). A missing family falls through to Qt/Windows font substitution (general Qt behaviour, not YASB-specific). Icons are private-use-area glyphs written into labels as `\uXXXX`; with the wrong font they render as tofu boxes (FAQ: "Why aren't the icons showing up correctly? ... status bar fonts are missing"). Defaults: **Segoe Fluent Icons** (Windows 11 built-in; Windows 10 needs manual install) and **JetBrainsMono Nerd Font (Propo)** (`JetBrainsMono NFP` under GDI; the DirectWrite/`native` engine needs the name `JetBrainsMono Nerd Font Propo`). `YASB_FONT_ENGINE` default `gdi`. Font engine choice changes which family names resolve. User's styles.css lists both names as fallbacks (`--icons-font: "JetBrainsMono NFP", "JetBrainsMono Nerd Font Propo"`).
- Nerd Font dependence is high: nearly all gallery themes use PUA glyphs in `label`. WinRice must list fonts as a pack "requirement" and install/verify them separately (fonts install = per-user file + HKCU `Fonts` registry value = residue).

---

## 7. Reload, CLI, autostart, what YASB writes outside the config dir

**Reload (2.x)**
- `watchdog` observer on the config dir (non-recursive) plus every directory of imported CSS files; reacts to `config.yaml`, `styles.css` and imported `.css` files by **MD5 content hash change** (`core/watcher.py`).
- Stylesheet change -> in-place restyle (`on_styles_modified`), no restart; invalid CSS keeps the old one.
- Config change -> validated; if the dumped config (excluding `watch_*`) differs, **the whole process restarts** (`reload_application` spawns a new detached process with `--restart-wait` and quits). Invalid config: alert, old config kept. Screen add/remove also triggers the same restart.
- `watch_config: false` / `watch_stylesheet: false` disable watchers. `yasbc reload` forces the restart.
- Writing config then styles in quick succession can cause two reloads; WinRice should stop YASB (`yasbc stop`), swap files, then `yasbc start`, which is exactly what the official Themes Manager does (`_apply_config`).

**yasbc (CLI version 1.1.7)** commands: `start`, `stop` (`-f/--force`), `reload`, `enable-autostart`, `disable-autostart` (both with `--task`), `enable-crash-dumps`, `disable-crash-dumps`, `monitor-information`, `show-bar`/`hide-bar`/`toggle-bar` (`-s/--screen <name>`), `update`, `set-channel stable|preview`, `migrate-config`, `log`, `reset`, `config-dir`, `cloud`, `help`; global `-v/--version`, `-c/--config` (prints config dir), `-s/--silent`. Control path is a named pipe (`CLI_SERVER_PIPE_NAME`) with `ACK` replies. `yasbc migrate-config` rewrites `config.yaml` after creating `config.yaml.bak` (removes/renames deprecated keys by YAML path).

**`yasbc reset`**: asks confirmation, kills `yasb.exe`/`yasb_themes.exe`, deletes `config.yaml` and `styles.css` in the config dir, and clears everything inside `%LOCALAPPDATA%\YASB` (files and subfolders). It does **not** remove other files in the config dir (`.env`, `yasb.log*`, `notes.json`, ...).

**What YASB writes outside the config dir / zero-residue inventory (2.x)**

| Location | Created by | Removed by |
|---|---|---|
| `HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Run` value `YASB` (data = path of `yasb.exe`) | `yasbc enable-autostart`, tray "Enable Autostart", Setup Wizard last page | `yasbc disable-autostart` / tray; **not** removed by MSI uninstall as far as seen (not verified) |
| Task Scheduler task `YASB Reborn` (root folder, logon trigger, current user, needs admin) | `yasbc enable-autostart --task` | `yasbc disable-autostart --task` (admin) |
| `%LOCALAPPDATA%\YASB\` (created on import of `app_data_path`, even at startup) with: `last_update_check`, `github_token`, `github_copilot_token` (plaintext tokens), `claude_usage_cache.json`, `claude_token_history.json`, `codex_usage_widget_cache.json`, `quick_launch_*.json`, `currency_rates.json`, `hacker_news_cache.json`, `taskbar_pinned.json`, `systray_state_*.json`, `wallpaper_thumbnails\`, `yasb_cava_config_*`, open-meteo location file, traffic data, `cloud\` (YASB Cloud) | runtime | `yasbc reset` (contents), manual |
| `%LOCALAPPDATA%\Microsoft\Windows\Fonts\*.ttf` + `HKCU\...\Fonts` values + `WM_FONTCHANGE` broadcast | Setup Wizard font install (JetBrainsMono Nerd Font from `downloads.yasb.dev` or GitHub fallback, Segoe Fluent Icons from `aka.ms`) | not removed by uninstall |
| `%USERPROFILE%\Pictures\YASB_Screenshots\*.png` | bar right-click "Take Screenshot", control_center screenshot action | manual |
| `%TEMP%\yasb-updates\` | `yasbc update` / updater dialog downloads MSI | manual |
| `HKLM\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\...` + `{config}\dumps\` | `yasbc enable-crash-dumps` (admin) | `yasbc disable-crash-dumps` |
| Windows wallpaper (user setting) | wallpapers widget | not restored |
| Windows power plan, volume, mute, DND, brightness, theme (dark mode toggle) | widget interactions | user |
| `HKLM\Software\Classes\AppUserModelId\YASB.YetAnotherStatusBar` (DisplayName, IconUri); `HKCR\yasb-themes` URL protocol -> `"[TARGETDIR]yasb_themes.exe" "%1"`; Start Menu shortcut "YASB"; **system PATH entry** (`add_to_path: True`); `C:\Program Files\YASB` | MSI (`all_users: True`, per-machine, needs admin; upgrade code `{3f620cf5-07b5-47fd-8e37-9ca8ad14b608}`) | MSI uninstall |
| `%APPDATA%\...\YASB` toast/AppId, notification registrations | runtime (not audited) | - |

Config-dir residue: `yasb.log` (1 MiB x up to 6 files), `.env`, `yasb_colors.css`, `*.json` widget data, `launchpad\`, `dumps\`, `*.bak/*.backup`.

---

## 8. Installation, uninstall, version compatibility

- **Winget id**: `AmN.yasb` (docs; winget-pkgs manifests folder `manifests/a/AmN/yasb` has 2.0.5 to 2.0.9). **Scoop**: `scoop bucket add extras; scoop install extras/yasb` (manifest installs the same MSI via URL, `bin`: `yasb.exe`, `yasbc.exe`, `yasb_themes.exe`, shortcut "YASB"; no `persist`, no uninstaller script). **Chocolatey**: `choco install yasb`. **MSI**: `yasb-<version>-x64.msi` / `yasb-<version>-aarch64.msi` from GitHub releases; preview `yasb-preview-<arch>.msi`; dev `yasb-dev-<arch>.msi` (3.x). **Python**: needs Python >= 3.14, run `python src/main.py`.
- Package managers install stable only. Installed executables: `yasb.exe` (bar, GUI), `yasbc.exe` (CLI), `yasb_themes.exe` (Themes Manager and `yasb-themes://` handler), `yasb_cloud.exe`.
- Scoop extracts the MSI rather than running it (general Scoop behaviour for `.msi` with no installer block, **not verified here**), so the registry keys/PATH/URL protocol of the MSI may be absent on Scoop installs; WinRice should not assume `yasb-themes://` is registered.
- **Uninstall**: MSI uninstall (Add/Remove Programs or `winget uninstall AmN.yasb`) removes `C:\Program Files\YASB`, the MSI-owned registry keys, shortcut and PATH. Per the inventory in section 7, config dir, `%LOCALAPPDATA%\YASB`, HKCU `Run\YASB`, Task Scheduler task, user fonts and screenshots are **not** MSI-owned. (MSI removal of the HKCU Run value is not verified.)
- Requirements: Windows 10/11 (3.x: "built for Windows 11, may work on Windows 10"); Segoe Fluent Icons; Nerd Font recommended.
- **First-run Setup Wizard** (when neither `config.yaml` nor `styles.css` exists): installs fonts, picks tiling WM (GlazeWM/Komorebi/None), picks widgets/layout, writes default `config.yaml` and `styles.css`, optionally enables autostart.
- **Compatibility / breaking changes in the last 12 months** (release notes via `gh api repos/amnweb/yasb/releases`):
  - **v2.0.0 (2026-04-28)** breaking: `server_monitor` `servers` changed from list of strings to list of `{name, url}` (auto-migrated with a warning); `container_padding`, `hide_empty_workspaces`, `label_shadow`, `container_shadow` removed; default commands removed from root `komorebi` and `glazewm` blocks; deprecated fields stripped before validation; `yasbc migrate-config` and `yasb-themes://` protocol added; new CSS engine (animations, gradients); systray rewritten (SetWindowsHookEx).
  - **v2.0.6 (2026-08-07)**: AI Chat widget removed (breaking).
  - v2.0.7 (2026-09-11) added Audio Visualizer, Codex Usage, adaptive bar style, taskbar grouping, YASB Cloud; v2.0.8 (2026-11-07) notifications menu, window switcher previews; **v2.0.9 (2026-11-27)** fixes only, 2.x to LTS, blocks auto-update to 3.x.
  - Many theme-relevant renames since v1.9: `distance` -> `offset_top`, `volume_icons` -> `icons`, `maximised` -> `maximized`, `PowerPlanConfig.update_interval` removed (events), Wallpapers `gallery.*` simplification, Taskbar `animation.type` removed, GlazewmWorkspaces `hide_empty_workspaces` removed (see `deprecation.py` registry; each is stripped with a log warning, so old configs still load).
  - **3.0 dev** breaks everything: new `config.yaml` shape, QML layouts/themes/widgets, `watch` option removed, Wi-Fi widget replaced by Network widget.
- Pydantic pins in 2.x: `pyqt6==6.10.2`, `pydantic==2.14.1`, `pyyaml==6.0.3` (via `safe_load`, so YAML cannot instantiate Python objects), `watchdog==6.0.0`.

---

## 9. Community theme sharing (as of 2026-12-02)

- **Gallery repo**: `github.com/amnweb/yasb-themes` (72 themes). Layout: `themes/<uuid>/` containing `config.yaml`, `styles.css`, `theme.json`, `readme.md` (70 of 72), `image.png` (screenshot), `assets/preview-N.jpg` (**only preview JPGs, no fonts/icons/scripts**; 101 jpg total in `assets/`). Index files: `themes.json` (id -> `{id, name, description, style, config, readme, image, author, publish_date, widgets[]}` with absolute `raw.githubusercontent.com` URLs), `featured.json`.
- **Submission**: via an issue template (`[create-theme]: <name>`), a bot builds the PR from an uploaded ZIP with `config.yaml` + `styles.css`; updates by PR; quality-only review (colors, contrast, structure, screenshot taken with YASB's tool). **There is no security review criterion in CONTRIBUTING.md.** Daily automated compatibility check against the latest release; failing themes are disabled after 7 days.
- **Install paths**:
  1. Themes Manager `yasb_themes.exe` (tray "Get Themes"): reads `https://api.yasb.dev/yasb-themes/themes.json` with fallback `https://raw.githubusercontent.com/amnweb/yasb-themes/refs/heads/main/themes.json`; install downloads **only `styles.css` and `config.yaml`** from `https://api.yasb.dev/yasb-themes/themes/<id>/` (fallback raw GitHub), validates `config.yaml` with the same pydantic models (`_theme_config_errors`: schema + every referenced widget instance exists and its options validate), then `yasbc stop`, **overwrites config.yaml and styles.css in the config dir**, `yasbc start`. It does **not** inspect `run_cmd`, `exec`, `run_after`, keybindings or `@import`. A manual "Backup config" writes `config.yaml.backup` / `styles.css.backup` (restore/export ZIP available); install itself does not auto-backup in this code path (the docs claim "backing up your existing config files"; the code path read, `ThemeInstallWorker.run`, does not call backup: **docs/code mismatch, see Disagreements**).
  2. Deep link `yasb-themes://<id>`: id must match `[a-zA-Z0-9_-]{1,64}`; opens the Themes Manager for that theme (registered by MSI in HKCR).
  3. Website `yasb.dev` themes page (install button emits the deep link).
- **Dangerous content actually present in the gallery** (static grep of the 72 `config.yaml`): 5 configs use `exec_options.run_cmd` (`curl.exe https://ipinfo.io`, `powershell ... InputLanguage`, `powershell nvidia-smi ...`), 23 reference `yasb.custom.CustomWidget`, 2 use `wallpapers.run_after` (`wal -s ... {image}`, and `cmd.exe /c start /min powershell ./yasb.ps1`), and `callbacks.on_*: "exec ..."` is ubiquitous: `exec cmd /c Taskmgr` (37x right-click), `exec cmd.exe /c start ms-settings:*`, `exec start_menu` (16x), `exec explorer C:\`, `exec cmd /c start https://ipinfo.io/{data[ip]}`, and one `exec powershell.exe -Command "Start-Process https://github.com/...; Start-Process https://rroll.to/iHgSMg"` (URL-opening promo/rick-roll style link, 2 themes). So **a strict no-exec validator would reject or heavily rewrite a large share of real themes**; the benign subset (Task Manager, ms-settings URIs, explorer, built-in `start_menu`/`quick_settings`/`search`/`notification_center`) is a finite list WinRice could map to safe named actions.
- **3.x sharing**: addons repo `amnweb/yasb-addons` (not read), `manifest.json` (`id`, `type: widget|theme|layout|config`, `title`, `description`, `version`, `released`), installed by `yasbc addons install <id>` or from any GitHub link (warns: "An addon runs with your user rights: it can read, change and delete your files"; refuses `.exe`/`.dll`). A `config` addon replaces the entire config folder after a ZIP backup in `%USERPROFILE%\.config\yasb-backups`.

---

## 10. YASB 3.x (dev) differences, for forward planning

(Source: `main` @ `6475c963`, docs in `docs/`; widgets are QML and **were not audited individually**.)

- Config shape: `update_check`, `theme`, `bars{name: {enabled, layout, theme, screens, edge(top|bottom|left|right), align, length, thickness, margin{}, reserve_space, always_on_top, hide_on_fullscreen, auto_hide(never|always|maximized), backdrop, animation{type: none|slide|fade, duration}, widgets{slot: [names]}}}`. Slot and widget names validated by regex (`^[A-Za-z][A-Za-z0-9_-]*$`, optionally `author.name`). **No `widgets:` options block, no `callbacks`, no `exec` in `config.yaml`.** `$env:NAME` expansion still exists; `.env` read at start only. The `watch` option was removed (always watches `config.yaml`, layout/theme/widget QML).
- Themes are `themes\*.qml` with root `Theme { colors{...} bar{...} popup{...} menu{...} }`; layouts are `layouts\*.qml`; widget option overrides are `widgets\<Name>\<Name>.qml`.
- **QML can run code**: widgets can use the `Process` service ("Runs a program or command line... `shell: true` runs through cmd.exe"), `FileStore` ("can read and write any file your Windows account can"), `Hotkey`, `Environment`, all Qt Quick types (so JS, network `Image`/XHR, `Qt.openUrlExternally`; the latter two are general Qt facts, not verified in YASB docs). Themes and layouts are QML too, so a QML file is a program, not data. Official wording for addons: "An addon runs with your user rights".
- Therefore a **declarative-only guarantee is not achievable for 3.x packs by inspecting `config.yaml`**; it would require a QML parser/allowlist (only `Theme`/`colors`/`bar`/`popup`/`menu` property bindings, no JS expressions except `dark ? A : B`, no imports other than `QtQuick` and `Yasb.Themes`).
- Autostart, CLI, `yasbc reset`, `config-dir`, `set-channel stable|preview|dev`, `addons` (new), `reload` (restarts), Setup wizard (writes `config.yaml`, `layouts\<style>.qml`, `themes\yasb.qml`; refuses to run if a 2.x `config.yaml` exists).
- 3.x Themes Manager (`yasb_themes.exe`) and `yasb-themes://` are replaced by the Addons window and `yasbc addons`.

---

## 11. Implications for the WinRice pack format and validator

(These are recommendations derived from the facts above, not YASB statements.)

1. **Pin the target generation.** v1 should target **YASB 2.0.9 (stable, LTS, `AmN.yasb`)**. Record `yasb_version` (and `schema_version`) in the pack manifest and refuse to apply to an installed YASB 3.x. Plan a separate "yasb3" pack type later; 2.x packs do not carry over, and 3.x packs are QML programs.
2. **Pack = `config.yaml` + `styles.css` + optional assets**, mirroring what the official gallery ships (only these two files are installed by the official manager). There is no YASB asset mechanism, so WinRice must define its own: ship images/fonts inside the pack, copy them to a **WinRice-owned folder** (e.g. `%LOCALAPPDATA%\WinRice\packs\<id>\assets`) and **rewrite** in the final `styles.css` the `url()` paths to that absolute folder (YASB accepts absolute `url()`; it resolves relative ones against the css file folder, so placing assets next to `styles.css` in the config dir would also work but pollutes the config dir and breaks zero-residue unless tracked). Same for `wallpapers.image_path` (absolute folder required) and `applications.app_list[].icon`. Use a placeholder token (such as `${PACK_ASSETS}`) in the pack and substitute at install; never rely on `$env:`.
3. **Validation layers** (all offline):
   - L1 YAML: parse with a safe loader (YASB itself uses `safe_load`); reject anchors/aliases bombs, reject duplicate keys, limit size.
   - L2 Schema: validate against the **v2.0.9 tag's `schema.json`** (JSON Schema 2020-12, 59 widget `type` consts discriminated by `type`, `additionalProperties:false` everywhere). That reproduces YASB's own "unknown key = error" rule and rejects any `type` outside the 59 built-ins (so no plugin/script type exists). Re-generate the schema on each YASB release; do not use `main`'s schema.json.
   - L3 Allowlist/denylist on **key paths**, because the schema types most dangerous fields as plain `str`:
     - **Reject (or strip with a user-visible report)** every key in the section-4 table classified Critical/High: `exec_options.run_cmd`, `run_after`, `app_list[].launch`, `menu_list[].command|uri|path`, `quick_actions.actions[].command`, `cli_command`, `codex_path`, `config_path`, root `komorebi.*_command`, root `glazewm.*_command`, all `*.token|api_key|secret|password`, `servers[].url`, `*.host`, `glazewm_server_uri`, `data_path`, `state_storage_path`, `ssh_config_path`, `custom_engines[].url`, `binance.domain`.
     - **Whole widget types to deny by default** (command/credential/privacy): `yasb.custom.CustomWidget`, `yasb.applications.ApplicationsWidget`, `yasb.launchpad.LaunchpadWidget`, `yasb.quick_launch.QuickLaunchWidget`, `yasb.vscode.VSCodeWidget`, `yasb.codex_usage.CodexUsageWidget`, `yasb.claude_usage.ClaudeUsageWidget`, `yasb.copilot.CopilotWidget`, `yasb.github.GithubWidget`, `yasb.server_monitor.ServerMonitor`, `yasb.glucose_monitor.GlucoseMonitor`, `yasb.libre_monitor...`, `yasb.obs.ObsWidget`, `yasb.cava.CavaWidget`, `komorebi.control.KomorebiControlWidget`, `yasb.update_check.UpdateCheckWidget`, `yasb.notes/todo` (if `data_path` set). `yasb.home.HomeWidget`, `yasb.control_center...`, `yasb.wallpapers...` are allowable only after stripping the command keys.
     - **Callbacks and keybindings**: parse the string with the same rule as YASB (first token, space-split with quote regex); allow only verbs from a per-widget non-exec allowlist (section 4); treat `exec`, `exec_custom` and any unknown verb as violation; optionally map a small whitelist of benign exec patterns (`exec start_menu|quick_settings|search|notification_center|widget|launcher`, `exec cmd /c Taskmgr`, `exec cmd.exe /c start ms-settings:<page>`) to named WinRice actions. Apply the **same check to `keybindings[].action`** (it is the same parser) and also bound `keybindings[].keys` (global hotkey hijack; reject `win+` combos that Windows reserves or that conflict with the user's existing hotkeys).
     - **Reject `$env:` and `%VAR%`** in any string (obfuscation/exfil channel); the user's own template relies on `$env:RICE_HOME`, which a pack must not.
     - Limit numerics that cost resources: `update_interval` lower bounds are already in the schema for most widgets; additionally cap `animation.duration`, bar count and widget count.
   - L4 CSS: allow `@import` only of the single literal `yasb_colors.css` (and require `system_colors: true` then), reject every other `@import` (arbitrary local file read), allow `url()` only with a relative path to an asset in the pack that exists and has an image extension (`png/jpg/jpeg/svg/gif/webp/ico`) or `data:image/*`, reject `http(s):`, `file:`, `qrc:`, UNC (`\\host\...`), drive-absolute paths and `..` traversal; reject `qproperty-`/`-qproperty-` except the 7 adaptive-bar properties; enforce size limit. Beware the YASB comment stripper `//.*` (it eats URLs on a line), so validate after applying YASB's own preprocessing order.
   - L5 Dependencies: declare required fonts (JetBrainsMono Nerd Font Propo, Segoe Fluent Icons) and required YASB features (`system_colors`, `windows_app_bar`, komorebi/glazewm presence). Detect them; never auto-install fonts silently (font install leaves HKCU registry values and files).
4. **Apply/rollback protocol** (zero residue):
   - Snapshot before: `config.yaml`, `styles.css`, `.env` untouched, `yasb_colors.css`, list of config-dir files, HKCU `Run\YASB`, Task `YASB Reborn`, Windows wallpaper (path + fit mode), and the `%LOCALAPPDATA%\YASB` directory file list (or just track created files by diffing).
   - Apply sequence copying the official manager: `yasbc stop` (wait for exit; the Themes Manager waits up to 10 s for process exit), write both files (atomic replace), `yasbc start`. Do not rely on hot reload: a config change restarts the whole process anyway; a stylesheet-only change restyles in place.
   - Rollback: restore the two files byte-for-byte, delete anything the pack added (assets folder, generated `yasb_colors.css` if it did not exist before, per-pack wallpaper), restore the wallpaper only if the pack changed it, remove autostart entries only if WinRice added them.
   - YASB itself writes `%LOCALAPPDATA%\YASB\*` and `yasb.log` on every run: WinRice should treat them as YASB-owned, not pack residue; do not delete them on rollback (YASB would have them without WinRice), but do not let packs write there.
5. **Do not let a pack touch**: `.env`, `watch_*`, `debug`, `update_check`, `show_systray`, root `komorebi`/`glazewm` blocks, any token/secret, `windows_app_bar` is acceptable (reserves screen space; reverts when YASB exits).
6. **Pack metadata WinRice needs that YASB does not provide**: pack id, version, author, license, `yasb_version` range, required fonts, required apps (komorebi/glazewm), screenshot, list of widget types used (the gallery already derives this: `themes.json` `widgets[]`), hash of every file, and a declared capability list (network yes/no; opens URL yes/no) computed by the validator, not self-declared.
7. **Import path from the gallery**: the gallery's raw URLs are stable and content is only `config.yaml` + `styles.css` + jpg previews, so WinRice can import community themes by id with the same two-file fetch, then run L1-L5 and show the user a diff of stripped fields. Expect most existing themes to need rewriting of `exec` callbacks and 23/72 to use CustomWidget.

---

## Disagreements

- **Docs vs code on install backups.** `docs/Styling.md` says the Themes Manager's one-click install "automatically download[s] and activate[s] the theme, backing up your existing config files". The code path read (`ThemeInstallWorker.run` -> `_download_theme` -> `_theme_config_errors` -> `_apply_config`) never calls `_backup_config`; backups are created only by the manual "Backup config" action (writes `*.backup`). Code is the stronger source; treat install as **overwriting without automatic backup** (there could be a backup step in the UI layer before `ThemeInstallWorker` starts; I did not trace the UI handler).
- **FAQ vs code**: FAQ says "Restart YASB after changes" for CSS and for `yasbc` hot reload; the watcher implements live reload of CSS and (via restart) config. Code is stronger.
- **Docs `config` filename**: Configuration.md says the file is named `config` or `config.yaml`; code only opens `config.yaml`.
- **Latest "release" definition**: GitHub marks `dev` (3.0.0 Dev) as newest, but it is a pre-release; `v2.0.9` is the "Latest" stable. The brief's "current YASB release" is read as stable v2.0.9, with 3.x covered separately.

## Not verified

- Whether `yasb-themes://` and the MSI registry keys exist on Scoop installs (Scoop extracts the MSI, per general knowledge); whether MSI uninstall removes `HKCU\...\Run\YASB` (almost certainly not, but the MSI uninstall was not run or inspected).
- Whether Qt's stylesheet `url()` ever fetches `http(s):` or `file:` URLs (YASB passes them through untouched; Qt behaviour is not confirmed from Qt docs here). WinRice should reject them regardless.
- Rich-text label injection: labels are `QLabel` text; whether `<img>`/`<a>` markup in `label` strings can load local files or links was not tested. The label parser only special-cases `<span ...>` segments.
- Performance cost of CSS `transition` animations: no numbers found in docs, issues or source; only qualitative warnings (FAQ, `dimensions.width: auto`). Needs a benchmark (CPU use with N animated widgets) if WinRice wants a cost rating.
- Relative-path handling for file-type options (`app_list[].icon`, `wallpapers.image_path`, `notes.data_path`) beyond `expanduser`: I did not check each widget; assume process working directory.
- `quick_launch` providers were classified from schema and grep, not read individually (clipboard history, file search, snippets typing, kill_process, system_commands behaviours inferred from names and the `ssh.py` write calls).
- `wifi` connect/disconnect actions, `bluetooth` pairing, `windows_desktops` and `taskbar` mutations were not audited line by line.
- The 3.x per-widget QML and the `amnweb/yasb-addons` repository were not read; 3.x claims about QML capabilities beyond what `Process`, `FileStore` and the addons doc state (JS, XHR, `openUrlExternally`) are general Qt knowledge.
- Whether the Themes Manager UI shows a confirmation/backup prompt before calling `ThemeInstallWorker` (see Disagreements).
- GitHub release notes for v2.0.1 to v2.0.5, v2.0.7 and v2.0.8 were skimmed via the releases list only; the "breaking changes" list is complete for v2.0.0 and v2.0.6 (the only releases whose notes state breaking changes in the last 12 months) but a minor key rename in a patch release could have been missed. The deprecation registry in `deprecation.py` is the authoritative list of renames/removals still tolerated.
- Windows Task Scheduler `YASB Reborn` task and HKCU Run entries were read from source, not observed on a live system. The user's machine was not inspected (read-only brief; only the two files named in the brief were read).
- Exact behaviour of `$env:` inside `styles.css` (not expanded; confirmed only by absence of code) and of `yasb_colors.css` when `system_colors: false` but `@import` present (assumed: logged missing file, CSS continues).

## Sources

1. YASB v2.0.9 source tree (tag `v2.0.9`, commit b3202da613d1a50e31ecb22d2224f327bf5643b1, 2026-11-27): https://github.com/amnweb/yasb/tree/v2.0.9 - amnweb. Tier 1. Files read: `src/settings.py`, `src/env.py`, `src/cli.py`, `src/build.py`, `src/core/config.py`, `core/watcher.py`, `core/bar_manager.py`, `core/utils/css_processor.py`, `core/utils/widget_builder.py`, `core/utils/controller.py`, `core/utils/system.py`, `core/utils/system_colors.py`, `core/log.py`, `core/tray.py`, `core/validation/{config,bar,deprecation}.py`, `core/validation/widgets/**`, `core/widgets/base.py`, `core/widgets/yasb/*.py`, `core/widgets/services/**` (selected), `core/ui/views/themes.py`, `core/ui/views/welcome.py`, `core/utils/win32/system_function.py`, `schema.json`.
2. YASB 2.x docs in repo at v2.0.9 (`docs/Configuration.md`, `Installation.md`, `Styling.md`, `CLI.md`, `Keybindings.md`, `FAQ.md`, `widgets/(Widget)-Custom.md`, `widgets/(Widget)-Wallpapers.md`): https://github.com/amnweb/yasb/tree/v2.0.9/docs - amnweb, 2026-11-27. Tier 1.
3. YASB `main` (3.0.0 Dev, commit 6475c963ae..., 2026-12-02): https://github.com/amnweb/yasb - amnweb. Tier 1. Docs read: `docs/Configuration.md`, `Getting-Started.md`, `Themes.md`, `Addons.md`, `Installation.md`, `CLI.md`, `Widgets.md`, `Writing-Widgets.md`, `services/(Service)-Process.md`, `types/(Type)-FileStore.md`; code: `src/core/validation/{config,bar}.py`.
4. GitHub Releases API for amnweb/yasb (`gh api repos/amnweb/yasb/releases`), notes for v2.0.0, v2.0.9, dev; release list v1.4 to v2.0.9, dev: https://github.com/amnweb/yasb/releases - 2026-12-02. Tier 1.
5. yasb-themes repository (commit 9fca4ba27148e6b8f5db9a9323262ee4feed0b5a, 2026-11-30): https://github.com/amnweb/yasb-themes - amnweb and contributors. Tier 1 for format and CONTRIBUTING; tier 2 for community theme contents (static grep of 72 `config.yaml`/`styles.css`).
6. Scoop Extras manifest `bucket/yasb.json` (v2.0.9): https://raw.githubusercontent.com/ScoopInstaller/Extras/master/bucket/yasb.json - ScoopInstaller. Tier 1 (package metadata).
7. winget-pkgs `manifests/a/AmN/yasb` directory (versions 2.0.5 to 2.0.9): https://github.com/microsoft/winget-pkgs/tree/master/manifests/a/AmN/yasb - Microsoft/community. Tier 1 (package listing). Winget id `AmN.yasb` also from source 2 (`Installation.md`).
8. User's own config (read-only comparison): `C:\Users\Eren\.dotfiles\windows-rice\yasb\config.template.yaml` and `styles.css`. Local file, tier 1 for what the user runs today.
9. `qt-css-engine` (named dependency, not read): https://github.com/Video-Nomad/qt-css-engine - referenced by `pyproject.toml` and `docs/Styling.md`. Tier 1 reference only.

Local working copies (not part of the deliverable; untrusted data, nothing run): scratchpad `yasb-v2` (v2.0.9), `yasb-src` (main), `yasb-themes`.
