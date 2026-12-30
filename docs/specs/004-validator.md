# Spec 004: Validator rules and fixtures (milestone M2)

Status: approved by the user on 2026-12-15. Amended 2026-12-18 (section 5.4, DP-002), approved by the user. Amended 2026-12-23 (section 5.5, own schema checker, L3-006, L3-007), approved by the user. Amended 2026-12-23 (section 5.6, L4-010 and L4-012: verb list per type from source, fixed-code verbs allowed, argument shapes), decided by the user. Amended 2026-12-25 (sections 5.7 and 5.7.1, L5 loosened after the gallery run: L5-008, L5-009, new L5-013, findings cap), approved by the user. Amended 2026-12-25 (section 5.7, L5-011 also covers an import or `:root` block formed in the output), approved by the user. Amended 2026-12-25 (section 5.6, L4-023 values without a secret, L4-032 on titles, icons and tooltips and the exact span rule), decided by the user. Amended 2026-12-26 (sections 5.7 and 7.2: a `:root` block is dropped whole, as YASB drops it; new L5-014), decided by the user. Amended 2026-12-26 (step 7d: L5-006 refuses parentheses, quotes and whitespace; L5-011 `problem=output`), reversible details within sections 7.2 and 7.3. Amended 2026-12-30 (section 8: the surrogate-pair row, from the PyYAML harness's first run, and the line-break row).
Inputs: spec 001 (§3 layout, §4 manifest, §6 validator, §7 consent, §11 acceptance), spec 002 (F3, F4), spec 003 (§11 CLI conventions, §13), ADR 0005 §4, ADR 0006, ADR 0007 §2, ADR 0009 (levels 4 and 6), ADR 0010 §2–3, `docs/research/2026-12-02-yasb-config-reference.md` (cited as "research §N"), `docs/research/2026-12-04-m0-spikes.md` §5 (cited as "spike 5"), `docs/milestones.md` M2.

Where this spec makes a choice the sources don't make, the user approved it on 2026-12-15; the bigger ones are listed in section 15.

## 1. Goal and scope

M2 builds the part of WinRice that decides what a pack may do: it reads a pack folder offline and says exactly what would be installed, what was removed, and which commands exist.

- **In M2:** manifest parsing, layers L1–L6 (spec 001 §6), the deprecated-key step, the command list, stripping, WinRice's canonical YAML and CSS output, the install plan data, fixture packs, `winrice validate`, the performance check and a fuzzing run.
- **Not in M2:** turning the plan into a desired state and applying it (spec 005, M3), fetching and archive extraction (M4; ADR 0005 §4 has its own checks), the consent UI and native dialog (M5), the gallery import (M7).
- The validator lives in `winrice-core::pack`: pure, no system access, builds on Linux (ADR 0009). Reading a folder from disk is done by the caller (the CLI now, `fetch` later), which hands the validator an in-memory file tree.

## 2. Inputs and outputs

### 2.1 Input
A **pack tree**: a list of entries `(relative path, kind, bytes)`, where kind is `file`, `dir` or `link` (any symlink, junction or other reparse point; the caller reports it, the validator rejects it). Plus the **context**: the pinned YASB version (2.0.9 now), its `schema.json`, its deprecation registry, the font allowlist, and the named-action table (section 6.3). These ship with WinRice and change only with a WinRice release.

### 2.2 Output: the validation report
- **Pack verdict:** `ok` or `rejected` (a pack-level rule failed: manifest, L1 on pack-level files).
- **Per component:**
  - **Verdict:** `ok` (no errors, no commands), `consent` (no errors, commands found, the stripped variant passes L3), `consent_only` (commands found, the stripped variant fails L3, so it installs only with commands; spec 001 §7), `rejected`.
  - **Outputs** (unless rejected): canonical `config.yaml` and `styles.css` in two variants, **with commands** and **without commands** (identical when there are no commands), as templates whose `${COMPONENT…}` placeholders spec 005 fills at plan time (section 7.4).
  - **Command list** (section 6) and the list of **widgets that lose something** without commands.
  - **Install plan data** (section 9).
- **Findings:** every rule hit, each with:
  - `rule` (id from section 5, for example `L2-004`), `severity` (`error`, `strip`, `remove`, `warning`, `info`), `component` (or none for pack-level), `file`, `line` and `column` (1-based, when the rule has a source position), `path` (YAML key path such as `widgets.clock.options.callbacks.on_left`, a CSS selector, or a file path), `message_key` (i18n key `validator.<rule>`, never a sentence, like spec 003's label keys) and `args`.
  - Sorted by component, file, line, column, rule, so the same pack gives the same report. At most 1,000 findings per pack, then one `info` that more were cut.

**Partial rejection:** a rejected component does not stop the others from being installed. A component that references a rejected one through `${COMPONENT:<id>}` is rejected too (L4-025). Only pack-level failures reject the pack.

Severities and what they do:

| Severity | Effect |
| :- | :- |
| `error` | the component (or the pack, for pack-level rules) is rejected |
| `strip` | the item enters the command list; it is kept in the with-commands output and removed or neutralized in the without-commands output (section 6.2) |
| `remove` | the item is removed from both outputs; shown as a warning |
| `warning` | shown, nothing changes |
| `info` | shown in details only |

### 2.3 Order
Manifest → L1 → per `yasb` component: L2 (YAML) → deprecated keys → L3 → L4 → L5 (CSS) → L6 → stripping → L3 again on both outputs. A component's later layers run only if the layers they read succeeded (L3 needs L2's tree; L5 needs `system_colors` from L2). Within a layer, all findings are collected, not only the first.

## 3. The model in one paragraph

WinRice never installs a pack's `config.yaml` or `styles.css` (spec 001 §6). It parses them into its own typed model, checks the model, and writes its own canonical text from it. So the question "would YASB read the same thing?" is asked once, about WinRice's output, which is simple by construction (every string quoted, ASCII only, no comments, no anchors, no `var()` except YASB's own colours). Parser differentials (section 8) are inputs where WinRice's reading of the pack and YASB's could differ; for each, WinRice either reads exactly what PyYAML / YASB's CSS preprocessor would read, or rejects.

## 4. Limits

No source gives these numbers; the user approved them on 2026-12-15. They are sized from the gallery (spike 5: 73 themes; the user's own config is 571 lines, its stylesheet 1,745 lines) with a wide margin, and they keep the worst case of a valid-sized input well inside the time budget (ADR 0006). A limit hit is an `error`.

| What | Limit | Rule |
| :- | :- | :- |
| `winrice.json` | 64 KiB | MF-002 |
| `config.yaml` | 512 KiB | L1-007 |
| `styles.css` | 1 MiB | L1-007 |
| one file in `assets/` | 4 MiB | L1-007 |
| one preview image | 4 MiB; at most 8 previews | L1-007, MF-011 |
| one wallpaper image | 16 MiB (= the store's blob cap, spec 003 §9) | L1-007 |
| one file in `scripts/` | 256 KiB | L1-007 |
| whole pack (files that would be read) | 128 MiB, 1,000 files | L1-008 |
| relative path length | 200 characters; folder depth 6 | L1-003 |
| YAML nesting depth (tree builder; `libyaml-safer` has no limit, spike 5) | 64 | L2-010 |
| YAML nodes | 50,000 | L2-011 |
| one YAML scalar | 64 KiB | L2-011 |
| CSS tokens | 500,000 | L5-012 |
| CSS block nesting | 32 | L5-012 |
| CSS `var()` resolution | YASB's own 10 passes (research §6) | L5-009 |
| bars | 8 | L6-001 |
| widget instances | 128 | L6-002 |
| grouper nesting | 4 | L6-002 |
| bar `animation.duration`, CSS `transition` durations | 1,000 ms | L6-003, L6-004 |

## 5. Rules

Outcome column uses the severities of section 2.2; "pack" means the whole pack is rejected. Every rule has at least one fixture (section 10); the fixture named here is the first one.

### 5.1 Manifest (MF; spec 001 §4, §9)
Not a layer of spec 001 §6; it runs first because everything else needs the component list.

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| MF-001 | `winrice.json` exists at the pack root. A folder without one but with subfolders that have one is a collection (spec 001 §4.2): the report lists the subpaths instead. | error (pack) | `mf-001-missing`, `mf-001-collection` |
| MF-002 | Valid UTF-8 JSON, at most 64 KiB, no duplicate keys | error (pack) | `mf-002-duplicate-key` |
| MF-003 | Matches WinRice's published pack-v1 JSON Schema: required fields, types, no unknown keys except `$schema` | error (pack) | `mf-003-unknown-key` |
| MF-004 | `schema_version` is 1; higher is refused with args `schema_version` and `supported`, and the UI words it by the update check (spec 001 §9) | error (pack) | `mf-004-newer-schema` |
| MF-005 | `name` (and `description`, when present) has `en`; language keys look like `en`, `tr`, `pt-BR`; name ≤ 80 characters, description ≤ 500 | error (pack) | `mf-005-no-en` |
| MF-006 | Component `id` matches `^[a-z0-9-]{1,32}$` and is unique | error (pack) | `mf-006-duplicate-id` |
| MF-007 | `slot` is `yasb` or `wallpaper` | error | `mf-007-unknown-slot` |
| MF-008 | A `yasb` component has `tool.name: yasb` and a valid semver range that includes the pinned version; a range only for `>=3` says "not supported yet" (spec 001 §4, §9) | error | `mf-008-range-excludes-pin`, `mf-008-yasb3` |
| MF-009 | `path` is `components/<folder>`, exists, is a folder, and no two components share it (one level only) | error | `mf-009-path-outside` |
| MF-010 | Every `fonts` entry is on the font allowlist (spec 001 §4) | error | `mf-010-unknown-font` |
| MF-011 | Every `preview` entry exists under `preview/`; at most 8 | error (pack) | `mf-011-missing-preview` |
| MF-012 | `version` is semver; `license` is an SPDX id (warning only) | error / warning | `mf-012-bad-version` |

### 5.2 L1 Files (spec 001 §3, §6; ADR 0005 §4)
ADR 0005 §4 checks archives during extraction (M4). L1 repeats the name checks, because the CLI and the future "local folder" source skip extraction.

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L1-001 | No symlink, junction or other reparse point anywhere in the pack | error (pack) | `l1-001-symlink` (gen) |
| L1-002 | No entry with `..`, an absolute path, a drive letter or a UNC prefix | error (pack) | `l1-002-traversal` (gen) |
| L1-003 | Names: no reserved device names (`CON`, `NUL`, `COM1`…), no `:` (alternate data streams), no trailing dot or space, no control characters or `<>"|?*`, no two paths equal ignoring case, path ≤ 200 characters, depth ≤ 6 | error (pack) | `l1-003-reserved-name` (gen), `l1-003-case-collision` (gen) |
| L1-004 | Only the allowed files per folder (spec 001 §3 table). In `preview/`: pack-level; in a component folder: that component. `.svg` is not an allowed asset type, so it fails here like any other disallowed type. Extra files at the pack root are not an error (L1-012) | error (pack) / error | `l1-004-exe-in-scripts`, `l1-004-dotenv`, `l1-004-svg-asset` |
| L1-005 | A `yasb` component has non-empty `config.yaml` and `styles.css` (YASB exits otherwise, research §1); a `wallpaper` component has at least one image | error | `l1-005-no-styles` |
| L1-006 | A `yasb` component has no subfolders other than `assets/` (subfolders allowed inside it) and `scripts/` (flat); a `wallpaper` component has no subfolders | error | `l1-006-extra-folder` |
| L1-007 | Per-file size limits (section 4) | error | `l1-007-oversize-config` |
| L1-008 | Per-pack total size and file count | error (pack) | `l1-008-too-many-files` (gen) |
| L1-009 | Content matches the extension: PNG, JPEG, WebP, GIF and ICO by magic bytes; `config.yaml`, `styles.css` and scripts are UTF-8 (BOM allowed) without NUL | error | `l1-009-png-is-exe` |
| L1-011 | A folder under `components/` that no component names is never installed | warning | `l1-011-orphan-folder` |
| L1-012 | Folders outside the layout (`.github/`, `.git/`, `docs/`) and extra files at the pack root (`.gitignore`, `CHANGELOG.md`) are ignored: never read, never installed | info | `l1-012-github-folder`, `l1-012-root-extra` |

L1-010 is unused: SVG support was dropped for v1 (an `.svg` file is handled by L1-004).

"(gen)" fixtures are built in memory by the test, because git on Windows can't check out those names or links (section 10.3).

### 5.3 L2 YAML (`config.yaml`; spec 001 §6, ADR 0010 §2, spike 5)
Parser: `libyaml-safer` with WinRice's surrogate-pair patch; WinRice's tree builder does the rest.

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L2-001 | UTF-8 (BOM allowed), no NUL, no character PyYAML's reader refuses as non-printable | error | `l2-001-nul` |
| L2-002 | Parses; the error carries line and column | error | `l2-002-unterminated-string` |
| L2-003 | Exactly one document; its root is a mapping | error | `l2-003-two-documents` |
| L2-004 | No anchor (on scalars or collections) | error | `l2-004-anchor` |
| L2-005 | No alias | error | `l2-005-alias-bomb` |
| L2-006 | No merge key: a plain `<<` in key position, with or without an alias | error | `l2-006-merge-key` |
| L2-007 | No tag (`!!str`, `!custom`, `!`, verbatim tags) and no `%TAG` directive | error | `l2-007-python-tag` |
| L2-008 | Every mapping key is a string after YAML 1.1 typing (`on:`, `1:`, `null:` and complex keys fail; the message says to quote the key) | error | `l2-008-bool-key` |
| L2-009 | No duplicate key in a mapping, compared after unescaping and typing (`a` and `"a"` are the same key). PyYAML keeps the last silently; WinRice refuses | error | `l2-009-duplicate-key` |
| L2-010 | Nesting depth ≤ 64 | error | `l2-010-deep` |
| L2-011 | Node count ≤ 50,000; scalar ≤ 64 KiB | error | `l2-011-huge-scalar` |
| L2-012 | A `\u` high-surrogate escape must be followed by a low-surrogate escape (decoded as one character); a lone half is refused | error | `l2-012-lone-surrogate` |
| L2-013 | No `$env:` in any key or value, matched case-insensitively **after** unescaping (YASB expands it in every string before validation, research §1) | error | `l2-013-env-escaped` |
| L2-014 | Plain scalars are typed with PyYAML 6.0.3's YAML 1.1 resolver (bool incl. `on`/`yes`/`off`/`no`, null incl. `~` and empty, int incl. octal `0…`, hex, binary and sexagesimal `1:30`, float only with a dot). A plain scalar that types as something JSON can't hold (timestamp, `.inf`, `.nan`, an int outside i64) is refused. Quoted scalars are always strings | error | `l2-014-timestamp` |

The exact resolver patterns are copied from PyYAML 6.0.3 `resolver.py` (YASB pins `pyyaml==6.0.3`, research §8) into a table in the code, with a test per pattern; this spec does not restate them.

### 5.4 Deprecated keys (DP; spec 001 §6)

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| DP-001 | A key in YASB's deprecation registry for the pinned version is removed, as YASB itself drops it on load | info (key removed) | `dp-001-gallery-deprecated` |
| DP-002 | A key in the registry's rename list moves to its new name; if the new key is already there, the old one is removed and the new one kept, as YASB does | info (key renamed) | `dp-002-volume-icons`, `dp-002-both-keys` |

The registry and its rules are in `docs/research/2026-12-18-yasb-deprecation.md`. It is applied the way YASB applies it, not by YAML path: every mapping the pinned `schema.json` types as one of its `$defs` (the root counts as `YasbConfig`, with the root schema's `properties`; a widget's `options` take the `$def` of the `*Entry` whose `type` const matches) gets the global entries plus that class's scoped ones, and a key that is a property of that `$def` is never touched (so `animation` stays where a model defines it). The walk follows `properties`, `items`, `additionalProperties` and `$ref` (chains included), and for `anyOf`/`oneOf` the branches that fit the node: a mapping takes the `$def` branch, a list the `items` branch, `null` none. At each mapping the keys are handled first, then the walk goes into the values that remain. If more than one `$def` branch fits a mapping, it is left as it is, so L3-001 reports any deprecated key in it as unknown (stricter than YASB, never looser); step 4 lists such places in the pinned schema, if any. A mapping the schema can't type (an unknown widget type) is left to L3-001. Each finding's `args` carry the key path, and for DP-002 the old and new names. DP findings are `info` although the key is removed or renamed: YASB does the same on load, so nothing the user would see changes. DP runs on the typed tree after L2 and before L3, so it ships with step 4, which brings `schema.json`. The registry is a table in the code, copied from the pinned version with a test per entry.

### 5.5 L3 Schema (spec 001 §6)

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L3-001 | The tree validates against the pinned YASB `schema.json` (v2.0.9: 59 widget types, unknown keys rejected). The finding gives the key path and the source line | error | `l3-001-unknown-option`, `l3-001-unknown-widget-type` |
| L3-002 | Every name in `bars.*.widgets.left/center/right` and `bars.*.style_adaptive_exclude` is defined under `widgets` | error | `l3-002-dangling-bar-ref` |
| L3-003 | Every grouper `widgets[]` name exists; no grouper contains itself, directly or through other groupers | error | `l3-003-grouper-cycle` |
| L3-004 | At least one enabled bar (YASB exits with no bars, research §1) | error | `l3-004-no-bars` |
| L3-005 | After stripping (section 6.2), both outputs pass L3-001…004. If the without-commands output fails, the component becomes `consent_only` and the finding names the reason; if the with-commands output fails, it is a validator bug and the component is rejected | info / error | `strip-customwidget-only-widget` |
| L3-006 | A widget entry key other than `type` and `options` is removed (YASB's widget builder ignores it) | remove | `l3-006-entry-extra-key` |
| L3-007 | A widget entry without `options` gets `options: {}`, as YASB reads it | info | `l3-007-entry-without-options` |

WinRice may be stricter than YASB here (JSON Schema doesn't do pydantic's lax coercions such as `"5"` for an int), never looser.

**How L3-001 checks the schema (amended 2026-12-23).** WinRice's own checker in `pack::schema`, not a JSON Schema crate:
- **The file:** the pinned `schema.json` is shipped in the binary from `crates/winrice-core/data/yasb-2.0.9/` and loaded once; a test checks its SHA-256 against the research note.
- **Keywords:** exactly those the pinned file uses, read only in schema positions (the keys of `properties` and `$defs` are names, and the contents of `default`, `const`, `enum` and `required` are data, so a property named `pattern` or `default` is an ordinary property): `$defs`, `$ref` (local `#/$defs/...` only; its only allowed siblings are annotations), `type` (a single string), `properties`, `required`, `additionalProperties` (`false` or a schema), `items`, `anyOf`, `const` and `enum` (string values only), `minimum`, `maximum`, `exclusiveMinimum`, `minItems`, `maxItems`; the annotations `default`, `title` and `description` are ignored. Anything else (another keyword, a `type` list, `additionalProperties: true`, a non-string `const`, a remote `$ref`, a `$ref` chain that returns to itself without consuming a tree level) fails loading with a validator error. A test loads the pinned file, so a YASB bump that brings any of these fails CI; supporting a new keyword is a spec amendment (for example `pattern` can't be a plain port: Python `re` and Rust `regex` differ). Draft 2020-12 meaning applies: an `integer` accepts a float with no fraction, as pydantic's lax mode does.
- **Self-check:** a test checks every `default` in the pinned file against its own property's schema (YASB validates defaults, so they must pass).
- **Widget entries:** each value of `widgets` must be a mapping with a string `type`; otherwise one L3-001 finding says what the entry is (`null`, a scalar, a list, no `type`, a non-string `type`). The `*Entry` branch whose `type` const matches is the only one checked, so its findings are exact (`widgets.clock.options.foo: unknown key`, with the line); a type no branch matches is one finding naming the type. Fixtures: `l3-001-unknown-widget-type`, `l3-001-widget-not-a-mapping`, `l3-001-widget-without-type`.
- **Other `anyOf`s** (11 shapes in 2.0.9, each branch a different kind of node): the branch whose `type` matches the node's kind is checked (`integer` and `number` both match a number); if none matches, one finding: "expected one of X, Y".
- **Entry keys (user, 2026-12-23):** WinRice does what YASB's widget builder does, which reads only `type` and `options` (`options` defaulting to `{}`): other keys are removed (L3-006) and a missing `options` is written as `{}` (L3-007) before the entry is checked, so the schema's `required: options` never fires.
- **Bounds:** the walk follows the tree, which L2 capped at depth 64 and 50,000 nodes, and each `$ref` it follows either consumes a tree level or is refused at load (above), so it can't loop.
- **Shared:** the same loaded schema types the mappings for DP-001 and DP-002 (section 5.4).
- **Tests:** a synthetic schema per keyword, at its boundaries (`exclusiveMinimum` at the value and above, `minimum` on a number below and at, `maxItems` at n and n + 1, a `required` key that is present but `null`), so mutation testing has something to kill. The fuzz target gets a dictionary of the 59 widget type strings, so random input reaches the option checks.
- **Known gap (user, 2026-12-23):** `schema.json` doesn't hold YASB's Python validators (`field_validator`, `model_validator`); for example `bar.py` refuses `width: "abc"` that the schema types only as a string, and a refused config makes YASB load no config at all. Step 4 lists every such validator in the pinned version in a research note; the ones that refuse input become L3 rules in a later M2 step, before the gallery differential test (step 9). Until then WinRice can pass a config YASB refuses.

### 5.6 L4 Commands and policy (spec 001 §6 L4, §7; research §3, §4, §11.3)

Root keys:

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L4-001 | Root keys other than `system_colors`, `tooltip`, `bars`, `widgets`, `update_check`, `komorebi`, `glazewm`: `watch_config`, `watch_stylesheet`, `debug`, `show_systray` are removed (YASB's defaults apply) | remove | `l4-001-debug-true` |
| L4-002 | `update_check` is always written `false` (ADR 0004 §3); a pack value of `true` gets a note | info | `l4-002-update-check-true` |
| L4-003 | Root `komorebi.*_command` and `glazewm.*_command` with a value | strip (trigger: tray menu) | `l4-003-root-komorebi` |

Callbacks and keybindings (parsed with YASB's rule, research §4: if the string has a space, split with `".+?"|[^ ]+` and strip the quotes; else the whole string is the verb; the first token is the verb):

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L4-010 | Verb is on that widget type's allowlist: the verbs YASB 2.0.9 registers for that type (`data/yasb-2.0.9/callback-verbs.json`, research note 2026-12-23, the only source) minus the ones L4-012 names. It has no arguments, or exactly one argument of an allowed shape: `switch_desktop <n>` (`windows_desktops`; `<n>` matching ASCII `^[0-9]{1,2}$`), `update_label <name>` (`weather`, `open_meteo`; `<name>` matching ASCII `^[A-Za-z0-9_-]+$`) | ok | `accept-appearance-only`, `accept-verb-arguments`, `accept-fixed-code-verbs` |
| L4-011 | The whole string matches an entry of the named-action table (section 6.3) | info; written as the table's canonical string | `l4-011-taskmgr` |
| L4-012 | Verb is `exec`, `exec_custom`, `open_media_source`, `open_cgm`, `empty_bin`, `close_app`, `delete_*`, `move_window_*`, an OBS control verb, or not registered by that type; or an allowed verb with any other arguments (for example `change_wallpaper <path>`, whose path YASB pastes into the `run_after` shell commands, kind `command`; every other case is kind `action`) | strip (callback → `do_nothing`, written explicitly: an omitted key would bring back YASB's default verb) | `l4-012-exec-callback`, `l4-012-empty-bin`, `l4-012-unknown-verb`, `l4-012-wallpaper-path`, `l4-012-bad-arguments` |
| L4-013 | Same check for `keybindings[].action` | strip (binding removed) | `l4-013-exec-hotkey` |
| L4-014 | `keybindings[].keys` includes `win`, or `ctrl+alt`, or `alt+shift` (case-insensitive, `+`-separated); a binding without one of these (a bare key, `ctrl+k`) fails | remove (the binding only, with a warning) | `l4-014-ctrl-only` |
| L4-015 | `keybindings[].keys` is not on the reserved list (`ctrl+c`, `ctrl+v`, `ctrl+x`, `ctrl+z`, `ctrl+a`, `alt+tab`, `alt+f4`, `win+l`, `win+d`, `win+e`, `win+r`, `win+tab`, …; the list is data kept with the validator) | remove (the binding only, with a warning) | `l4-015-alt-tab`, `l4-015-ctrl-c` |

**Verbs that run YASB's own fixed code (amended 2026-12-23, user):** these verbs the research note labels "strip" are allowed (L4-010), because the pack can't change what they run: `komorebi.active_layout`'s `next_layout`, `prev_layout`, `first_layout`, `flip_layout`, `flip_layout_horizontal`, `flip_layout_vertical`, `flip_layout_horizontal_and_vertical`, `toggle_tiling`, `toggle_float`, `toggle_monocle`, `toggle_maximize`, `toggle_pause` (they call `komorebic`); `taskbar` `toggle_window`; `recycle_bin` `open_bin`; `notifications` `clear_notifications`; `traffic` `reset_data`; `wallpapers` `change_wallpaper` without arguments (the `run_after` commands it triggers are in the command list through L4-021). The other strip-labelled verbs are either named by L4-012 or belong to a default-deny type that L4-020 removes (`cava` `reload_cava`, `codex_usage` `refresh`, `glucose_monitor` `open_cgm`). Hotkeys can bind the same verbs, but L4-014 and L4-015 limit which keys. **Menus and popups** ("indirect" verbs such as `toggle_menu`, `toggle_gallery`) are allowed because what a pack can put in them is checked where it is written: `home` and `control_center` items and `wallpapers.run_after` by L4-021, and the widgets whose menus launch arbitrary things (`launchpad`, `quick_launch`, `applications`, `vscode`, `github`, `server_monitor`, `komorebi.control`) by L4-020; fixture `l4-021-menu-allowed-item-stripped` (step 5b). The research read handlers, not every popup's code line by line.

Widgets and command-capable keys:

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L4-020 | A widget instance of a default-deny type (research §11.3): `custom.CustomWidget`, `applications`, `launchpad`, `quick_launch`, `vscode`, `codex_usage`, `claude_usage`, `copilot`, `github`, `server_monitor`, `glucose_monitor`, `libre_monitor`, `obs`, `cava`, `komorebi.control.KomorebiControlWidget`, `update_check` | strip (instance removed with every reference in bars, groupers and `style_adaptive_exclude`) | `l4-020-customwidget`, `l4-020-claude-usage` |
| L4-021 | A command item in an allowed widget: `wallpapers.run_after[]` entry; `home.menu_list[]` entry with `command`, `uri` or `path`; `control_center…quick_actions.actions[]` entry with `command` | strip (item removed) | `l4-021-run-after`, `l4-021-home-command`, `l4-021-home-uri`, `l4-021-control-center` |
| L4-022 | `notes` / `todo` `data_path` set (arbitrary file read and write, research §4) | strip (only the key is removed, YASB's default file applies) | `l4-022-notes-data-path` |
| L4-023 | A secret field with a value that can hold a secret: anything but the exact string `"env"` (YASB then reads the user's own `.env`), an empty string, or YASB's own default (`"0"` for `weather.api_key`; amended 2026-12-25). Fields: `api_key`, `token`, `secret`, `secret_env_name`, `password`, `*_password` (research §3) | error, even with consent (spec 001 §6) | `l4-023-weather-api-key` |
| L4-024 | A server URL or host field with a value other than YASB's own default for that field (for example `ws://localhost:6123`): `servers[].url`, `host`, `server_host`, `glazewm_server_uri`, `custom_engines[].url`, `binance.domain` (research §11.3) | error, even with consent (spec 001 §6) | `l4-024-server-url` |
| L4-025 | `wallpapers.image_path` entries and `applications.app_list[].icon` start with `${COMPONENT}` or `${COMPONENT:<id>}` and resolve to an existing folder (image_path) or file (icon) inside `assets/` or a wallpaper component of this pack; `<id>` is a component of the same pack and is not rejected (partial rejection, section 2.2). Anything else (absolute, drive, UNC, `..`, `~`, `%VAR%`) fails | error | `l4-025-absolute-image-path`, `l4-025-unknown-component` |
| L4-026 | A placeholder anywhere else, except at the start of a command token that names a file in `scripts/`, which must exist | error | `l4-026-placeholder-in-label`, `l4-026-missing-script` |
| L4-027 | `scripts/` has files no command refers to | warning | `l4-027-unused-script` |
| L4-030 | Widgets with system reach, allowed because the code is YASB's (spec 001 §6): `systray.SystrayWidget`, `notifications.NotificationsWidget`; named in the plan details. Also `power_menu.PowerMenuWidget` and the built-in power items of `home` (fixed shutdown, restart and sign-out commands from YASB's code); they are not in the command list | info | `l4-030-systray` |
| L4-031 | `wallpapers` with `change_automatically: true`: the plan marks the wallpaper slot "Changed by YASB" (spec 001 §2) | info | `l4-031-wallpaper-rotation` |
| L4-032 | Label-like strings: every string under a key containing `label`, `title`, `icon` or `tooltip` (they all reach YASB's rich-text labels; amended 2026-12-25). Every `<` must open a `<span` or `</span` tag, with `>` or whitespace right after the name, so no other tag (`<img`, `<a`, `<style`, `<qt`, `< img`) passes and YASB's removal of spans from icon parts can't join one together. A string with both `{` and `__` fails (blocks Python `str.format` attribute walks, research §4; a field can hide `}` inside an index, so it isn't cut out) | error | `l4-032-img-tag`, `l4-032-dunder-format` |
| L4-033 | High-risk tagging of command list entries (section 6.1); no verdict effect | info | `l4-033-encoded-powershell` |

### 5.7 L5 CSS (`styles.css`; spec 001 §6 L5, ADR 0010 §3, research §6, spike 5)

Processing order: decode → YASB's comment stripping, with YASB's own regexes (`/* */` and `//.*`, which also cuts `url(http://…)` lines) → `@import` check → second comment strip → `:root` variable extraction and `var()` substitution with YASB's algorithm → tokenize with `cssparser` → token checks → canonical output.

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L5-001 | UTF-8 (BOM allowed), no NUL | error | `l5-001-nul` |
| L5-002 | `@import` (both `"…"` and `url(…)` forms, after escape decoding) only of the exact string `yasb_colors.css` | error | `l5-002-import-file`, `l5-002-escaped-import` |
| L5-003 | `@import "yasb_colors.css"` only when the config has `system_colors: true` | error | `l5-003-import-without-system-colors` |
| L5-004 | No other at-rule (`@font-face`, `@media`, `@charset`…) | error | `l5-004-font-face` |
| L5-005 | No bad-url or bad-string token; blocks and parentheses balanced | error | `l5-005-bad-url` |
| L5-006 | `url()` only to a relative path of an existing image (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.ico`) inside the component's `assets/`; `http(s):`, `file:`, `qrc:`, `data:`, UNC, drive-absolute, rooted, `..`, `%`, `$`, parentheses, `'` and whitespace fail (the last three: YASB's URL regex would cut or misread the path; amended 2026-12-26). Accepted URLs are rewritten to the installed absolute path (section 7.4) | error | `l5-006-http-url`, `l5-006-absolute-path`, `l5-006-escaped-url` |
| L5-007 | Functions only from an allowlist: `var`, `rgb`, `rgba`, `hsl`, `hsla`, `qlineargradient`, `qradialgradient`, `qconicalgradient`, `linear-gradient`, `radial-gradient`, `conic-gradient`, `palette`, `url`, `cubic-bezier`, `steps`, `blur`, `scale`, `saturate`, `brightness`, `translate`, `translatex`, `translatey` (from spike 5's gallery count and research §6). `expression()` and anything else fail | error | `l5-007-expression` |
| L5-008 | `qproperty-` / `-qproperty-` (name matched case-insensitively) only for the adaptive-bar properties `railheight`, `islandradius`, `grouppadding`, `islands`, `edgeradius`, `borderwidth`, `bordercolor`; `fillbrush` (its value goes through the other L5 checks); `alignment` and `focusPolicy`; and `text` only when its value is one quoted string that, decoded, is `""` or at most 4 characters, each in a Unicode Private Use Area (U+E000–U+F8FF, U+F0000–U+FFFFD, U+100000–U+10FFFD). CSS reaches every label YASB draws, its own popups included, which the config can't; an icon-font glyph is all the gallery uses (amended 2026-12-25, section 5.7.1) | error | `l5-008-qproperty-other`, `l5-008-qproperty-text-words`, `l5-008-qproperty-text-escaped` |
| L5-009 | Every `var(--x)` is substituted from the pack's `:root` within 10 passes (research §6). The pack may not define a name `yasb_colors.css` defines (the 9 colours and their `-rgb` twins, 18 names); other `--yasb-*` names are ordinary variables. `var(--yasb-…)` of those 18 is kept for YASB only when `system_colors: true` and the import is there. A `var(` function (any case) left after substitution anywhere but a declaration's value (a selector, a property name, an at-rule prelude) is an error; one left in a value is L5-013 (amended 2026-12-25) | error | `l5-009-defines-yasb-var`, `l5-009-var-in-selector` |
| L5-010 | After substitution the text is tokenized again and every L5 check runs on the result, so a value spliced into a function name or URL (`--a: ur;` then `var(--a)l(x)`) is caught | error | `l5-010-var-splice` |
| L5-011 | The canonical output contains no `//` and no `/*`, so YASB's comment stripping is a no-op on it, and no `@import` or `:root { … }` that YASB's import or variable step would find in it (one formed inside a string, by a removed block, a variable or an escape; amended 2026-12-25). Also `problem=output`: the output, read back through WinRice's own front door, has a finding or gives other bytes, or holds `url(` or `${` outside a `url()` target, which YASB's URL rewrite or spec 005's rendering would read (amended 2026-12-26) | error | `l5-011-double-slash-in-string` |
| L5-012 | Token count and block nesting limits | error | `l5-012-deep-nesting` |
| L5-013 | A declaration whose value still has a `var(` function (any case) after substitution is removed from the canonical output; the finding names the variable. This covers an undefined name, the forms `var(--x, y)` and `var( --x )` that YASB's regex doesn't read, and a `--yasb-*` name L5-009 doesn't keep (such as `var(--yasb-accent)` with `system_colors: true` but no import). One leftover `var(` removes the whole declaration (section 5.7.1; added 2026-12-25) | remove | `l5-013-undefined-var`, `l5-013-fallback-and-case`, `l5-013-mixed-value`, `l5-013-system-name-without-import`, `l5-013-cap-then-error` |
| L5-014 | A declaration in a `:root { … }` block that isn't a variable (`--name: value;`). YASB removes the whole block, so it never reaches Qt; the output drops it the same way (section 7.2; added 2026-12-26) | info | `l5-014-root-declaration` |

A file records at most 100 L5 findings. The checks always run to the end of the file: past the cap, findings are counted but not listed, an `error` past the cap still rejects the component, and one finding L5-012 `problem=cap` (severity `info`, at the first finding left out) gives the number left out (added 2026-12-25; stopping early was safe only while every L5 finding was an error).

### 5.7.1 Loosening after the gallery run (amended 2026-12-25)

All 73 YASB gallery themes were run through L5 (`docs/research/2026-12-25-gallery-l5.md`): 20 had findings, 15 of them only for an undefined `var()`, a `qproperty-` name now allowed, or both. The user chose to accept these, and to reserve only the 18 system colour names among `--yasb-*` (no gallery theme depends on that alone: the 3 that define `--yasb-*` also redefine `--yasb-accent`). Still refused: a stray `}`, an import from outside the pack, and themes that redefine a system colour.

- **What removal changes:** YASB leaves a leftover `var(` as text and hands it to Qt. What Qt then draws is not verified. Removing the declaration is close to what YASB shows, but can differ in a shorthand (`border: 4px solid var(--x)` loses the width and style too) and where the removed declaration overrode a more general rule. The finding tells the author which declaration went.
- **When it is built:** with step 7 or right after it. L5 records each removed declaration's byte range (a declaration-aware walk with `cssparser`'s rule and declaration parsers instead of the flat token walk), and the canonical output leaves those ranges out. The L5-008 and L5-009 changes and the cap need no output and may come first.
- **Guard against removing a declaration that works**, both in CI: (1) a differential with step 8's harness: for every fixture and gallery stylesheet, YASB 2.0.9's own `CSSProcessor` runs on the same input; each declaration L5-013 removes must still contain `var(` in YASB's output, and no declaration whose value YASB fully resolved may be removed. (2) The gallery, fetched at a pinned commit (MIT), is a regression set with its expected findings recorded.
- **Fixtures:** `accept-css-features` gains `fillbrush`, `alignment`, `focusPolicy`, a glyph `text` and a `--yasb-bar-bg` variable. `l5-009-undefined-var` is renamed `l5-013-undefined-var` (accepted, one `remove` finding); `l5-009-defines-yasb-var` defines `--yasb-accent`.

### 5.8 L6 Cost (spec 001 §6 L6, ADR 0006)
Over-limit values are rejected, never clamped.

| Id | Checks | Outcome | Fixture |
| :- | :- | :- | :- |
| L6-001 | At most 8 bars | error | `l6-001-many-bars` |
| L6-002 | At most 128 widget instances, counted two ways: entries of `widgets`, and the widgets YASB builds from the bars (one per name in a bar's lists, a grouper building its members again each time it is used; corrected 2026-12-26). Grouper nesting ≤ 4 | error | `l6-002-many-widgets`, `l6-002-repeated-grouper` |
| L6-003 | Bar `animation.duration` ≤ 1,000 ms | error | `l6-003-slow-bar-animation` |
| L6-004 | Every CSS `transition` duration ≤ 1,000 ms | error | `l6-004-long-transition` |
| L6-005 | Short update intervals: `update_interval` under 1,000 ms on a millisecond-unit widget; `CustomWidget` `run_interval` under 10,000 ms. The unit per widget comes from YASB 2.0.9's source (the schema has no unit), kept as a table that a test checks against every widget the schema gives an `update_interval` (corrected 2026-12-26); 0, and a `CustomWidget` with `run_once: true`, start no timer and get no warning | warning | `l6-005-fast-interval` |

## 6. The command list and stripping

### 6.1 Entries
Every `strip` finding becomes one entry:
- `id`: stable within the report, `cmd-<n>` in key-path order.
- `kind`: `command` (starts a process or shell), `open` (opens a URL, file or protocol: `menu_list[].uri/path`, `open_media_source`, `open_cgm`), `action` (a verb L4-012 strips other than `exec` and the opening ones: `empty_bin`, `close_app`, `delete_*`, `move_window_*`, OBS, a verb the type doesn't register, or arguments of a shape L4-010 doesn't allow), `widget` (a default-deny type whose risk is network, credentials or privacy rather than a command line), `file` (`data_path`).
- `trigger`: `click-left` / `click-middle` / `click-right`, `hotkey <keys>`, `startup`, `timer <ms>` (`run_cmd` with `run_interval`), `wallpaper-change` (`run_after`), `tray-menu` (root komorebi/glazewm), `widget-ui` (a menu item the user clicks inside a widget).
- `component`, `widget` instance name and type (none for root keys), `path`, `line`, the **raw command** as YASB would see it (after unescaping; non-printing and bidirectional control characters shown as `\u{…}`).
- `risk`: `normal` or `high`, with the matched patterns. High-risk patterns (spec 001 §7; list is data, this is the start): downloads (`http://`, `https://` in a command, `iwr`, `Invoke-WebRequest`, `curl`, `wget`, `bitsadmin`, `certutil -urlcache`, `Start-BitsTransfer`); encoded PowerShell (`-enc`, `-e`, `-EncodedCommand`, `FromBase64String`); `-ExecutionPolicy Bypass`; script hosts (`wscript`, `cscript`, `mshta`, `rundll32`, `regsvr32`); `%VAR%` expansion; bidi or zero-width characters.
- `effect` without commands: `callback-neutralized`, `binding-removed`, `item-removed`, `key-removed`, `widget-removed` (with the bars and groupers it was removed from).

The **commands digest** is SHA-256 over the canonical list of `(component, path, kind, trigger, raw command)`, without line numbers, so a pack update that only moves lines doesn't ask for consent again, while any change to a command does (spec 001 §7, spec 002 F11).

### 6.2 Stripping (spec 001 §7)
The without-commands output is the with-commands output with every entry's `effect` applied:
- callback → `do_nothing`;
- keybinding → removed;
- command item (`run_after` entry, `menu_list` entry, `actions` entry, root command key, `data_path`) → removed;
- default-deny widget instance → removed together with every reference to it in bars, groupers and `style_adaptive_exclude`; a grouper left empty stays;
- `scripts/` is not part of the without-commands install.
Then L3-005 runs on the result. **Widgets that lose something** are listed per instance with a display name (i18n key `widget.<type>` plus the instance name) and the effects, which is what spec 002 F4's summary sentence uses ("these won't work then: weather widget, power menu").

### 6.3 Named actions (spec 001 §6 L4)
A small table, shipped as data, maps harmless `exec` strings to named actions that need no consent. Each entry has the accepted input forms (exact match after YASB's tokenization, case-insensitive for the program name) and one canonical output string. The v1 table (`exec explorer <folder>` is deliberately not in it, because explorer can open any file):
- YASB's keystroke built-ins, which start no process (research §4): `exec start_menu`, `exec quick_settings`, `exec notification_center`, `exec search`, `exec widget`, `exec launcher`; kept as written.
- Task Manager: `exec taskmgr`, `exec cmd /c taskmgr`, `exec cmd.exe /c Taskmgr` and similar → `exec taskmgr`.
- A Settings page: `exec cmd /c start ms-settings:<page>` (also `cmd.exe`), `<page>` matching `^[a-z0-9-]+$` → `exec cmd /c start ms-settings:<page>`.
Anything with extra arguments, redirection or other characters is not a match and goes to the command list.

## 7. Canonical output

### 7.1 YAML (`config.yaml`)
- **Content:** the typed tree after DP-001 and DP-002, L4 removals, named-action rewrites and (for the without variant) stripping; `update_check: false` added.
- **Form:** UTF-8 without BOM, but ASCII only; LF line endings; a final newline; block style; two-space indentation; sequences indented under their key; empty collections as `{}` and `[]`. Keys keep the input order.
- **Scalars:** every string, keys included, double-quoted, with `\"`, `\\`, control characters as escapes and every non-ASCII character as `\uXXXX` or `\UXXXXXXXX` (so a surrogate pair from the pack is written as one `\U` escape; PyYAML reads it as the same character Qt showed before). Booleans `true` / `false`; null `null`; integers in decimal; floats always with a dot and, when needed, an exponent with an explicit sign (PyYAML 1.1 reads `1e5` as a string).
- **Header:** one comment line naming the pack identity, commit and component, and saying the file is generated.
- **Dropped:** comments, original formatting and quoting, deprecated keys (renamed ones appear under their new name), removed root keys, and in the without variant the stripped items. Accepted in decisions.md (2026-12-04, risk 3).

### 7.2 CSS (`styles.css`)
- **Content:** the token stream after preprocessing and `var()` substitution, without the declarations L5-013 removes; every `:root { … }` block YASB's regex matches is dropped whole after substitution, as YASB drops it (L5-014 notes any other declaration in it; amended 2026-12-26); `@import "yasb_colors.css";` kept when allowed; `var(--yasb-…)` kept only for the 18 system names with `system_colors: true` and the import; `url()` rewritten (section 7.4).
- **Form:** `cssparser` serialization of the accepted tokens; whitespace normalized (one rule per line); UTF-8 without BOM; no comments. Until the implementation step below is done, the CSS output refuses non-ASCII.
- **Required implementation step (before L5 output is written):** verify in YASB 2.0.9's source which encoding YASB reads `styles.css` and `config.yaml` with, and record the result in decisions.md. Only then may the CSS output contain non-ASCII characters. (`config.yaml` output is ASCII only regardless, section 7.1.)
- **Left to YASB on purpose:** `#RRGGBBAA` → `#AARRGGBB` and `-qproperty-` → `qproperty-` (token-local rewrites that can't change what L5 checked).

### 7.3 Guarantees (tested)
1. **Round trip:** WinRice's own front door accepts its output with no finding, and parsing the output gives the same model (YAML: same typed tree; CSS: same token stream, as spike 5 showed for `cssparser`).
2. **Determinism and idempotence:** the same model gives the same bytes; canonicalizing an output again changes nothing.
3. **YASB reads the same thing:** for YAML, PyYAML 6.0.3 `safe_load` of the output equals the model as JSON (a differential harness, section 10.4); for CSS, YASB's preprocessing of the output only does the two rewrites of 7.2 and the `yasb_colors.css` import.
4. **Nothing unchecked reaches the output:** no `$env:`, no anchor, alias, tag or merge key, no comment, no relative `url()`, no `var()` but the 18 system `--yasb-*` names.

### 7.4 Placeholders and paths
The validator returns outputs as templates: `${COMPONENT}` / `${COMPONENT:<id>}` in `image_path`, `icon`, consented script paths, and the `url()` targets. Spec 005 renders them with the materialized folder (`<state>\packs\<pack>@<commit>\<component>`, spec 001 §5) before planning, so the plan hash covers final bytes (ADR 0007 §2). Rendering only substitutes known placeholders with an absolute path written with forward slashes; it is part of `pack` and tested for both outputs. The CLI renders with a stand-in root (section 11).

## 8. Parser differentials

Each differential has a fixture under `differential/` (section 10) with its expected result. "Same" means WinRice reads what YASB would; "reject" means WinRice refuses because it can't promise that.

YAML (ADR 0009 level 4, spec 001 §11, spike 5):

| Case | Result |
| :- | :- |
| merge key carrying an `exec` callback | reject (L2-006) |
| `"\x24env:PATH"`, `$ENV:PATH`, `$Env:` in a key | reject (L2-013) |
| `enabled: on`, `yes`, `NO` (plain) vs `"on"` (quoted) | same: bool vs string (L2-014) |
| `010` (octal 8), `0x1F`, `1:30` (sexagesimal 90), `1e5` (string), `1.0e+5` (float) | same (L2-014) |
| a timestamp-looking plain scalar `2026-12-14` | reject (L2-014) |
| surrogate pair `"\udb81\udf17"`; lone `"\udb81"` | WinRice reads one character; PyYAML 6.0.3 keeps two surrogate code points, which Qt's UTF-16 joins into the same character, and the output writes it as one `\U` escape, which PyYAML reads as one (the harness compares with pairs joined; amended 2026-12-30); reject (L2-012) |
| flow list closed at its key's indentation (gallery) | same: accepted |
| duplicate key | reject (L2-009; PyYAML keeps the last) |
| tab in block indentation | reject (L2-002; PyYAML also refuses) |
| BOM, CRLF, `%YAML 1.1` | same: accepted |
| U+2028 / U+0085 inside a plain scalar (YAML 1.1 line breaks) | same as PyYAML when the continuation is indented (compared by the harness, 2026-12-30); unindented, a syntax error (L2-002) |
| callback `"\"exec\" cmd"` (quoted verb), leading spaces, a tab instead of a space | same tokenization as YASB: exec, exec, unknown verb |
| `!!python/object/apply:os.system` | reject (L2-007) |

CSS:

| Case | Result |
| :- | :- |
| `//` inside `url(http://…)` and inside a string | same truncation as YASB, then reject (L5-005 / L5-011) |
| `\75 rl(…)`, `u\72l(…)`, `@im\70ort` | decoded like `cssparser`, then L5-006 / L5-002 |
| `expression(…)` | reject (L5-007) |
| unterminated string, `url(bad url.png)` | reject (L5-005) |
| `var()` splicing a function name or URL | reject (L5-010) |
| `/* … */` opened inside a string | same as YASB's regex |
| `@import "YASB_COLORS.css"` | reject (exact match only, L5-002) |
| `#RRGGBBAA` | passed through for YASB's rewrite |

## 9. Install plan data and the hand-off to spec 005

For each component that isn't rejected, the report holds what spec 005 needs to build a desired state (spec 003 §2, §13) and what spec 002 F3/F4 shows:
- slot, tool requirement (pinned YASB version), fonts;
- the two canonical outputs (templates) and their SHA-256;
- files to materialize: relative path, size, SHA-256, and whether they belong to the without-commands install (`assets/`, wallpaper images: yes; `scripts/`: only with commands);
- components it references through `${COMPONENT:<id>}`: when only this component is installed, spec 005 materializes the referenced component's files without filling its slot (for example `walls`' images for a `bar` that points at `${COMPONENT:walls}`);
- the command list, commands digest, widgets that lose something;
- flags: wallpaper managed by YASB (L4-031), system-reach widgets (L4-030), `system_colors` (so the residue contract row for `yasb_colors.css` applies, spec 001 §8).
The validator does not know the user's current state (slots, installed YASB); spec 005 combines the two.

## 10. Fixtures

### 10.1 Layout
In `crates/winrice-core/tests/fixtures/packs/` (ADR 0009 level 4 names `tests/fixtures/packs/`; inside the core crate because `pack` is there):
```
packs/
  accept/          valid packs: appearance only, wallpaper only, two components, named actions
  rules/           one folder per rule hit: <rule id lowercase>-<slug>, e.g. l2-004-anchor
  strip/           stripping cases (ADR 0009: dangling reference, CustomWidget without exec_options)
  differential/
    yaml/          section 8 YAML cases
    css/           section 8 CSS cases
  gallery/         one MIT gallery theme with deprecated keys (licence file kept)
  perf/            the typical pack of section 12
  regressions/     inputs found by fuzzing, named fuzz-<target>-<short hash>
```
Each fixture is a complete, small pack folder plus `expected.json`; it is self-contained so it can be read on its own (no shared base).

### 10.2 `expected.json`
```json
{
  "pack": "ok",
  "components": {
    "bar": {
      "verdict": "consent",
      "findings": ["L4-012@config.yaml:14", "L4-020@config.yaml:31"],
      "commands": 2,
      "widgets_losing": ["weather", "launcher"]
    }
  },
  "outputs": "expected/"
}
```
- `findings` lists rule ids with file and line; the test compares the exact set (not the messages).
- `outputs` (optional) points to expected canonical files (`bar.with.config.yaml`, `bar.without.config.yaml`, `bar.styles.css`) for output fixtures; the test compares bytes.
- Expected files are changed only by hand and reviewed in the diff; there is no "accept current output" switch.

### 10.3 Generated fixtures
Cases git can't store on Windows (symlinks, junctions, `CON`, `:` names, case-only collisions, 1,000+ files) are built in memory in the test file `generated.rs`, with the same expected-result format, and listed in the catalogue as "(gen)".

### 10.4 Checks over the catalogue
- **Coverage:** a test reads the rule table (the validator exports its rule ids) and fails if a rule has no fixture whose expected findings include it (ADR 0009 coverage rule).
- **Round trip:** every fixture with outputs runs the guarantees of section 7.3 (1, 2, 4).
- **PyYAML harness:** a small Python script loads every expected YAML output with PyYAML 6.0.3 `safe_load` and compares it with WinRice's model dumped as JSON (guarantee 3). It runs in CI: the Linux job gets Python (and PyYAML 6.0.3).

## 11. CLI: `validate`

`winrice validate <pack dir> [--component <id>] [--emit <dir>] [--json]`
- Reads the folder (refusing links, L1-001), validates, prints the report. It touches no state and needs neither `--state-dir` nor `--root` (spec 003 §11 requires them for the engine commands).
- `--component` limits the report to one component (pack-level rules still run).
- `--emit <dir>` writes both canonical outputs per component, rendered with the stand-in root `C:/WinRice/packs/<component>` so they can be read and diffed.

Text output (example):
```
Pack: Catppuccin Mocha 1.2.0 (local: D:\packs\catppuccin)
  bar (yasb)        needs consent: 2 commands
    Without commands these lose something: weather (widget removed), clock (right click)
    cmd-1  high   click-right  clock     exec powershell -enc SQBFAFgA...
    cmd-2  normal startup      weather   CustomWidget run_cmd: curl.exe https://wttr.in
    warning L4-001 config.yaml:3  debug removed (YASB default applies)
  walls (wallpaper) ok: 5 images, 41.2 MB
Install plan: 2 slots, font JetBrainsMono Nerd Font Propo, YASB 2.0.9
Result: valid (1 component needs consent)
```
- `--json` prints the report of section 2.2 with a `format_version: 1` field.
- **Exit codes** (spec 003 §11 conventions): `0` the pack is valid (every component `ok`, `consent` or `consent_only`); `1` rejected (pack or any component) or an error such as a missing folder. JSON says which. Rejected and error share the code.

## 12. Performance and fuzzing

- **Typical pack** (`perf/typical`): one `yasb` component with a 600-line config (40 widget instances, 5 `exec` callbacks), a 2,000-line stylesheet, 20 assets (2 MB), and a wallpaper component with 5 images (40 MB).
- **Budget:** validating it in memory (input tree to report, including SHA-256 of every file) takes under **200 ms**, median of 20 runs, release build, on the reference machine of ADR 0006 (the developer's PC is measured too; both numbers recorded in decisions.md). Image files are sniffed, never decoded.
- **Worst case:** any input inside the limits of section 4 finishes in under 2 s; the fuzz timeout enforces it.
- **Fuzzing** (ADR 0009 level 6): `cargo-fuzz` targets `manifest`, `yaml_front_door` (parser, tree builder, typing), `callback_parser`, `css` (preprocessing, substitution, tokenizer, checks), `validate_pack` (a whole in-memory pack from structured input). Each target asserts the guarantees of section 7.3 (1, 2) on anything it accepts, so a broken round trip counts as a crash. Seed corpus: all fixtures and the 73 gallery files. Run on `ubuntu-latest` (or WSL) for at least 30 minutes per target, with `-timeout=2 -rss_limit_mb=1024`. Archive extraction and `winrice://` fuzz targets belong to M4.

## 13. Acceptance

- Every fixture in `accept/`, `rules/`, `strip/`, `differential/`, `gallery/` and the generated set gets exactly its expected verdict and findings; output fixtures match byte for byte.
- The coverage test passes: every rule id has a fixture.
- Spec 001 §11 items for M2: every key path in research §4 is detected by L4; every forbidden CSS form in L5 is rejected; each parser differential (merge key, `\x24env`, `$ENV:`, `//` inside `url()`) is caught.
- The without-commands output of every fixture contains no command key and no script reference (checked by walking the output, not by trusting the strip list); the with-commands output contains exactly the listed commands.
- Both outputs of every accepted fixture pass L3 (or the component is `consent_only`, as expected).
- The round-trip and PyYAML checks of section 10.4 pass.
- `perf/typical` validates in under 200 ms (section 12); the numbers are recorded in decisions.md.
- The fuzzing run of section 12 finds no crash, timeout or out-of-memory; anything it found earlier is in `regressions/`.
- `winrice validate` prints the plan, the command list and the widgets that lose commands, in text and JSON, with the exit codes of section 11.

## 14. Notes on the sources

Differences found while writing this spec; this spec follows the first-named source.
- Spec 001 §6 numbers the layers L1 Files … L6 Cost; research §11.3 numbers them L1 YAML … L5 dependencies. Spec 001 wins.
- Research §11.3 allows `data:image/*` in `url()`; spec 001 §6 L5 allows only images in `assets/`. Spec 001 wins (L5-006).
- Spec 001 §7 and spec 002 F4 use "power menu" as an example of what stops working without commands, but `PowerMenuWidget` is not on research §11.3's default-deny list or in spec 001 §6 L4. Decided: `PowerMenuWidget` and HomeWidget's built-in power items are allowed with a note, like systray.
- Spec 001 §6 says server URLs are always rejected; some such fields have a YASB default (`glazewm_server_uri: ws://localhost:6123`), and secret fields can hold `"env"`. Decided: only YASB's default URL and only the exact value `"env"` are allowed (L4-023, L4-024). Amended 2026-12-25 (user): a secret field may also be empty or hold YASB's default, since neither holds a secret.
- Spec 001 §3's table makes any other file at the pack root an error, which includes `.gitignore` and `CHANGELOG.md`, while folders like `.github/` are ignored. Decided (overrides spec 001 §3): extra root files are ignored with an `info` and never installed (L1-012).
- ADR 0003 says wallpapers are often 5–20 MB; the store caps a blob at 16 MB (spec 003 §9, decisions 2026-12-06). This spec caps wallpaper images at 16 MiB; the store cap stays as it is.
- ADR 0009 level 6 lists archive extraction and the `winrice://` grammar among fuzz targets; they arrive in M4, so M2 fuzzes only the `pack` parsers.
- Spec 003 §11 requires `--state-dir` and `--root` on every CLI command; `validate` touches no state.

## 15. Decisions (user, 2026-12-15)

1. **Partial rejection:** yes; other components can still be installed. A component that references a rejected one through `${COMPONENT:<id>}` is rejected too.
2. **Extra root files** (`.gitignore`, `CHANGELOG.md`): ignored with an `info`, never installed (overrides spec 001 §3's table).
3. **Weak or reserved hotkeys** (L4-014, L4-015): remove just that binding, with a warning.
4. **L6 caps:** over-limit values are rejected (error), no clamping; the numbers in sections 4 and 5.8 stand.
5. **Secret fields:** only the exact value `"env"` is allowed; any other value is rejected.
6. **URL fields:** only YASB's default value is allowed (for example `ws://localhost:6123`); anything else is rejected.
7. **`PowerMenuWidget`** and HomeWidget's built-in power items: allowed with a note, like systray; not in the command list.
8. **Named-action table:** section 6.3 is the v1 set as written; `exec explorer <folder>` is not added.
9. **SVG:** dropped for v1; `.svg` is not an allowed asset type, there are no SVG checks and no XML parser dependency.
10. **Label markup:** only `<span>` is allowed.
11. **Encoding:** YASB 2.0.9's source is checked for the encoding it reads `styles.css` and `config.yaml` with before L5 output is implemented (required step, section 7.2); until then the CSS output refuses non-ASCII.
12. **`notes` / `todo` `data_path`:** strip only the key.
13. **PyYAML differential harness:** runs in CI (the Linux job gets Python).
14. **Cross-component references:** when only `bar` is installed and it points at `${COMPONENT:walls}`, `walls`' files are materialized without filling the wallpaper slot.
15. **Exit codes:** `1` for both rejected and error.
16. **Wallpaper images:** capped at 16 MiB; the store cap is unchanged.
17. **JSON Schema library for L3:** a JSON Schema crate (for example `jsonschema`) with YASB's own `schema.json`; ADR 0010 has a dated note. **Replaced 2026-12-23 (user):** WinRice's own checker for the keywords the pinned file uses (section 5.5): exact findings for the widget entry by `type`, one schema walk shared with DP, no regex or URL dependencies at the trust boundary, and a test that fails on a keyword it doesn't know.

## 16. Not decided here
- How the report becomes a desired state, the materialized folder's exact keys, and the YASB health check (spec 005).
- The consent screen wording and the native dialog (spec 002 F4, ADR 0007; built in M5).
- Gallery import and its regression set (M7).
- Archive extraction limits (ADR 0005 §4, M4).
