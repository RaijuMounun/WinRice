# WinRice decision log

Project decisions, newest first. This is the full log: read the entries for the area you touch. The short current state, read every time, is `docs/status.md`. Add an entry whenever something is decided; don't rewrite old entries, supersede them. Architecture decisions that need a full write-up get an ADR in `docs/adr/` and a one-line entry here.

## Where things stood (2026-12-04; superseded by `docs/status.md`)

- **Phase:** M0 in progress (2026-12-04): skeleton and CI done; the Hyper-V test VM replaced the Sandbox and its no-op baseline is clean; spikes 3 (YASB MSI), 4 (standard-user UAC) and 2 (Mica) answered (2026-12-10, 2026-12-13, 2026-12-14), so all M0 spikes are done. M1 (engine) done 2026-12-14, its done condition run in the VM; M2 (packs and the validator) is next. Each feature still gets an approved spec before code.
- **Documents:** vision v0.2 (`docs/vision.md`, confirmed 2026-12-04); spec 001 (pack format) and spec 002 (UX flows) approved and revised after review; ADRs 0001–0007 accepted and revised after review; ADRs 0008–0010 accepted 2026-12-04. Milestone plan: `docs/milestones.md` (approved). Index: `docs/adr/README.md`.
- **Review:** the pre-production review (`docs/reviews/2026-12-04-preproduction-review.md`) was applied to all documents; finding-by-finding resolution in `docs/reviews/2026-12-04-review-resolution.md`.
- **Existing code:** assessed, `docs/assessment/2026-12-02-current-state.md`. A scaffold, not a prototype: IPC commands are stubs (magic strings, dummy content), no multi-file transaction / journal / manifest, a file that did not exist before an apply cannot be rolled back, Tauri config wrong (CSP null, unused `opener` grant, titlebar lacks window permissions). Worth keeping: `write_atomically` as a base (needs Windows lock/AV retry and failure-path tests), about 15–20% of the Rust and 10% of the frontend. cargo test 24 pass, clippy clean, tsc pass, no frontend tests. Keep / rewrite is decided after the architecture ADRs; the assessment recommends deleting `.agents/rules/`.
- **Competitors:** done, `docs/research/2026-12-02-competitors.md`. Closest direct competitor: OttoRice (.NET 10 GUI, GitHub/JSON packs, WinGet deps, claims transactional rollback; created 2026-08, 0 stars, inactive since 2026-08-25; claims unverified, read its source before positioning). Others are single-tool (YASB Themes Manager, Komorice), mod managers (Windhawk) or CLI dotfile managers (chezmoi). Lessons: Linux shell suites (end-4, HyDE, ML4W) only do best-effort uninstall and break when stacked; Nix home-manager's generations + atomic switch is the clean model to copy (snapshot per apply, rollback as a first-class operation, every change tracked in a manifest).
- **Open questions for pre-production:** see "Open" below.

## Open

1. (Done: spec 001 approved; revised after the 2026-12-04 review.)
2. (Done: ADRs 0001–0007 accepted; revised after the 2026-12-04 review.)
3. UI/UX design: spec 002 approved and revised; next is the clickable prototype with Claude design artifacts (included in Pro), no paid tools.
4. Pre-production gaps found on 2026-12-03: all closed (licence, privacy, ADRs 0008–0010 accepted) including the milestone plan (`docs/milestones.md`, approved 2026-12-04). The privacy statement must name the update check and pack fetches (ADR 0008 §3).
5. (Done: the review's open product choices and vision v0.2 confirmed, 2026-12-04.)
7. **Monetization (open, raised by the user 2026-12-04).** WinRice stays open source; the user needs to start earning (not necessarily from WinRice). Options discussed, nothing decided: sponsorships from the first public preview (GitHub Sponsors or similar; which payment services work for a developer in Turkey must be researched first, e.g. PayPal does not operate in Turkey); a paid build in the Microsoft Store with the same open code (the Krita model; also avoids SmartScreen, but Tauri has no MSIX output, ADR 0008); later, paid extras that don't touch safety or core features (for example creator tools or setup sync); a theme marketplace is too heavy for now. Realistic view: WinRice is most valuable as a portfolio project; faster income likely comes from freelance or internship work using the same skills.
8. **(Done 2026-12-14: the VM runs the baseline, spikes 3 and 4, and M1's done condition.)** **Test VM instead of Windows Sandbox (raised 2026-12-07; changed 2026-12-08).** The Sandbox is broken on the developer PC and is replaced by a Hyper-V VM (entry "Hyper-V test VM replaces Windows Sandbox"). Next: the user enables Hyper-V and downloads a Windows 11 ISO from Microsoft; then the VM is set up with a clean checkpoint. It blocks the same three things the Sandbox did: the no-op baseline with the improved snapshot, the YASB MSI and standard-user UAC spikes, and M1's done condition (a CLI apply and rollback with an empty diff).
9. **Registry symbolic links (from review finding 14, 2026-12-08; due with spec 005).** Registry keys are opened without `REG_OPTION_OPEN_LINK`, so a `REG_LINK` key under a managed key would redirect writes to another HKCU key. Harmless in M1 (only `HKCU\Software\WinRice-Test`), but before packs or the tool adapter can name registry keys, refuse links at every key level, as file reparse points are refused.
6. Uncommitted Gemini changes and the whole scaffold are removed in M0; nothing is reused, `write_atomically` included (2026-12-04).

## 2026-12-31: Third fuzz run (run 53027304889): clean; M2 step 9 done
- **Result:** all five targets ran 30 minutes with `-timeout=2 -rss_limit_mb=1024` and found no crash, timeout or out-of-memory:

  | Target | Runs |
  | :- | :- |
  | `manifest` | 24.5 M |
  | `yaml_front_door` | 985 k |
  | `callback_parser` | 5.2 M |
  | `css` | 86.6 k |
  | `validate_pack` | 55.3 k |

  This meets spec 004 §13's fuzzing item. Everything found earlier is in `packs/regressions/`: 8 inputs from the PR 30 review and runs 1 and 2.
- **Step 9 in total** (PRs #28–#33):
  - install plan data (§9);
  - the 200 ms budget: 27.7 ms on the developer PC, 34.3 ms in CI;
  - five fuzz targets, with the seed corpus replayed on every CI run.
  - **Fixed on the way:** three parser panics in the vendored libyaml-safer (patch 2), and two CSS writer round-trip bugs (a lone trailing `\`, a leading U+FEFF).
- **Next:** the M2 milestone review (security against ADR 0007, architecture against the ADRs and specs, performance, two models, a full mutation run), then M2.5.

## 2026-12-31: Second fuzz run (run 53021081915)
- **Result:** `manifest` (18.3 M runs), `yaml_front_door` (1.08 M), `callback_parser` (5.9 M) and `validate_pack` (98 k) ran 30 minutes each with no finding. `css` found a real writer bug, `cause=round_trip`, the first one the new cause caught.
- **The bug:** in `:root { … } \u{FEFF}`, the `:root` block is dropped (as YASB drops it), so the text starts with U+FEFF. The canonical writer copied it as is. WinRice's front door then read the output back and dropped the leading U+FEFF as a byte order mark, so the model differed, and the component was rejected. Nothing broken shipped, but a valid stylesheet was refused.
- **Fix:** CSS output that would start with U+FEFF gets a line break first, so the character stays as written. The PR 33 review chose this over the escape `\feff `, which Qt may not read the same way, since its scanner leaves the space that ends an escape. Unit test `a_leading_feff_is_kept_after_a_line_break`. The input is `packs/regressions/fuzz-css-e5f5b24a`; both were red first.
- **Next:** the full workflow runs a third time, since `canon.rs` changed.

## 2026-12-31: First fuzz run (run 53014234580)
- **Result:** `manifest`, `yaml_front_door` and `callback_parser` ran 30 minutes with no finding. `css` stopped after 22 minutes and `validate_pack` after 4, both on an L5-011 `problem=output` finding, which the targets treated as a crash.
- **Neither was a validator bug:**
  - The `css` input had `\` before a line break. PR 21 decided the CSS self-check refuses that (test `escapes_keep_their_whitespace`).
  - The `validate_pack` input had a NUL inside its config, which moved YAML text with `${COMPONENT}` into the stylesheet slot. L5-011 `problem=output` refuses `${` outside `url()` by the spec's own wording.
  - In both cases the component is rejected and nothing broken is written. That is spec 004 §12's "on anything it accepts".
- **Fix (after PR 32's review):** L5-011 `problem=output` now has a `cause`:
  - `unsafe_text`: `${` or `url(` that would be read again;
  - `line_break_escape`: a `\` delimiter, refused since PR 21;
  - `round_trip`: anything else, a CSS writer bug.

  The fuzz targets crash on `round_trip` and on L3-005 as an error, and take the two designed refusals as rejections. The first version of the fix ignored every L5-011 `problem=output`, which would have hidden writer bugs such as PR 30's lone trailing `\`. Both inputs are in `packs/regressions/`; each failed before its fix and now replays on every run.
- **Next:** the workflow runs again in full, since two targets fell short of 30 minutes.

## 2026-12-31: M2 step 9c, fuzz targets (spec 004 §12)
- **Targets:** `manifest`, `yaml_front_door`, `callback_parser`, `css` and `validate_pack` in `crates/winrice-core/fuzz/` (cargo-fuzz 0.13.2, libfuzzer-sys 0.4.13; its own workspace and lock file, so the main build never needs nightly). Each calls a hidden entry point in `pack::fuzz` that panics when something it accepted breaks guarantee 1 or 2 (spec 004 §7.3). The YAML target writes the canonical text of any tree the front door accepts and reads it back. The others validate a pack and check every output, and they treat an output self-check firing (L5-011 `problem=output`, L3-005 as an error) as a crash. `validate_pack` splits its input at NUL bytes into manifest, config and stylesheet, so one file can change while the others stay valid.
- **Seeds and regressions:** the fixture test `seeds_for_the_fuzz_targets` sends every file of the catalogue to the targets that read its kind on every CI run: fixtures, generated packs and, in CI, the gallery. Callback strings are taken from `on_…:` lines. With `WINRICE_FUZZ_SEEDS` it also writes the corpus and the 59 widget types as a libFuzzer dictionary. It replays `packs/regressions/fuzz-<target>-<hash>` (spec 004 §10.1) the same way.
- **Running:** `.github/workflows/fuzz.yml` is started by hand (workflow_dispatch, `minutes`, default 30). It runs one job per target on `ubuntu-latest` with nightly, `-timeout=2 -rss_limit_mb=1024`, and the dictionary for the YAML and pack targets. A crash uploads its input. The regular CI only checks that the fuzz crate builds. Fuzzing every PR would add a nightly install and minutes of runtime to each one.
- **Mutation testing:** `pack/fuzz.rs` and `policy::fuzz_callback` are test code and are excluded in `.cargo/mutants.toml`, like `sys/fake.rs`.
- **Review fixes (PR 30), before the first fuzz run:**
  - The reviewer's scratch fuzzing found three panics in the vendored `libyaml-safer` on untrusted YAML. With `panic = "abort"`, a pack could end the process. They are fixed as patch 2 (`vendor/libyaml-safer/PATCHES.md`), following libyaml's C behaviour.
  - It also found that a stylesheet ending in a lone `\` failed the CSS self-check (L5-011 `problem=output`). CSS reads that escape as U+FFFD, but the writer copied the `\`, and the line break after it made it a delimiter. A token whose source ends in an unescaped `\` is now written with U+FFFD in its place.
  - All five inputs are in `packs/regressions/`, red first.
  - `fuzz.yml` set `runner.temp` in a job's `env`, where it isn't allowed. The `minutes` input is now a number, and the job timeout follows it.
  - `validate_pack`'s parts are positional, so an empty config no longer shifts the stylesheet into its slot.
  - Each `check_report` assertion has a test that makes it panic.
- **New dependency:** `libfuzzer-sys`. The approved spec names cargo-fuzz, so it is the one dependency that choice brings. It lives only in the fuzz crate.

## 2026-12-31: M2 step 9b, the 200 ms budget (spec 004 §12)
- **Typical pack in memory, not in `perf/typical`:** `crates/winrice-core/tests/perf.rs` builds it (600-line config with 40 clock instances and 5 `exec` callbacks, 2,000-line stylesheet, 20 assets of 100 KB, 5 wallpapers of 8 MB, one font). 42 MB of images don't belong in git; spec 004 §10.1's `perf/` folder stays empty. A plain test checks the pack is what the spec says (sizes, `consent` with 5 commands, 25 files in the plans).
- **Measured** (release, median of 20, input tree to report including SHA-256 of every file): developer PC (AMD Ryzen 9 8940HX, 16 cores / 32 threads, 31 GB) **27.7 ms**; CI `ubuntu-latest` **34.3 ms**. No machine matching ADR 0006's reference (4 cores / 8 threads, 2020+) is at hand; the CI runner (4 vCPU) is the closest stand-in by core count, but it runs Linux, not Windows 11, so a Windows-only slowdown would not show; a Windows reference-class run is still missing. A plain test pins the pack's sizes with the spec's literal numbers (2 MB of assets, 40 MB of images, 40 clock instances, 5 `exec`; PR 29 review). Both well under 200 ms.
- **CI:** the Linux job runs the ignored timing test in a release build on every PR and fails above 200 ms; the number is in the log.

## 2026-12-31: M2 step 9a, install plan data (spec 004 §9)
- **Found at the start of step 9:** spec 004 §9 (the plan data each component hands spec 005) was in the approved spec but in no M2 step, so the report had none, and the step 9 budget ("including SHA-256 of every file") measured work that didn't exist yet. Done first, as 9a, before the performance check (9b) and fuzzing (9c).
- **Shape (my call, reversible):** `ComponentReport.plan` (`None` when rejected) holds `tool` (name, manifest requirement, pinned version), `fonts`, `outputs` (SHA-256 of `config_with`, `config_without`, `styles`, as templates before spec 005 fills placeholders), `files`, `references`, `wallpaper_by_yasb` (L4-031), `system_reach` (L4-030 widget names) and `system_colors`.
- **`files`:** a YASB component's `assets/**` (both installs) and `scripts/*` (`with_commands_only`), a wallpaper component's top-level images; `config.yaml` and `styles.css` are not listed, since the canonical outputs replace them. Path relative to the component folder, size, lowercase hex SHA-256, sorted by path.
- **Flags from findings:** L4-030 and L4-031 are read from the component's findings before the report cuts them at 1,000, so the cut can't drop a flag.
- **Review fixes (PR 28):** plans were built, and every file hashed, for every manifest component before any check; 100 components sharing one folder (MF-009) took 35 s in a debug test. Plans are now built after all layers, only for components with no error and only when the pack passed (test first). Also: tests for a `consent` component's plan, flags read before the 1,000 cut, and the wallpaper component's empty flags; `1 image` and `1.0 MB` (not `1000.0 KB`) in the CLI. `system_reach` keeps the finding's key path, so a name over 256 bytes is cut with `…`, and it comes from the with-commands tree (documented on the field).
- **CLI:** the text output adds `Install plan: <n> slots, font(s) …, YASB <pin>` and `<n> images, <size>` for a wallpaper component (spec 004 §11 example); `--json` carries the whole plan.

## 2026-12-31: M2 step 8c, the gallery regression set

Reversible details within spec 004 §5.7.1 guard 2. The user chose to fetch the gallery at a pinned commit.
- **The fetch:** CI's `core-linux` checks out `amnweb/yasb-themes` at `408a6681e31445546acd497ce91a40f15dd743ad` (MIT) and sets `WINRICE_GALLERY` for the whole job. A test checks that `ci.yml` pins the same commit as the record.
- **One theme, one pack:** each theme with a `config.yaml` and a `styles.css` becomes a one-component pack, component `bar`, holding those two files only. `theme.json`, `readme.md`, `image.png` and `assets/preview-*.jpg` are the gallery's own listing, which YASB never reads; with them, every theme failed L1-004.
- **The record:** `tests/fixtures/gallery/expected.json` holds the commit and, per theme, the pack and component verdicts and every finding (rule, severity, file:line:column, path, args). `the_gallery_gets_its_recorded_reports` compares and lists each theme that differs. `WINRICE_BLESS=1` rewrites the record, and the diff of the record shows what changed.
- **Shared catalogue:** the PyYAML pairs and the CSS harness cases now come from one `catalogue()`: fixtures, generated packs, and the gallery when it is fetched. Both differentials therefore cover the gallery too.
- **PR 26 review fixes:** the record also holds each component's commands, commands digest, widgets that lose something, and a SHA-256 of each output. With `WINRICE_GALLERY` set, fewer than 73 themes fails the run. The CI test checks the env line, the repository and the checkout path. Only `WINRICE_BLESS=1` rewrites the record, and never with `CI` set.
- **First record:** 73 themes, 12 consent and 61 rejected, mostly through L4-025 (131 hits) and L4-023 (40). Whether those should become removals is still an open question (status.md). CSS: all 77 gallery cases match YASB's `CSSProcessor`.

## 2026-12-30: M2 step 8b, the CSSProcessor harness

Reversible details within spec 004 §5.7.1 and §10.4. The user chose to vendor the YASB file.
- **Vendored:** YASB's `src/core/utils/css_processor.py`, copied unchanged from tag `v2.0.9` (commit `b3202da`, git blob `13dc7f1`), is in `crates/winrice-core/tests/differential/vendor/`. YASB's MIT licence and a note sit beside it. It only runs in CI. A YASB upgrade replaces the file from the new tag, and the diff shows what changed.
- **Stronger than the guard §5.7.1 asked for:** for every fixture and generated `styles.css` L5 found no error in, YASB's preprocessing up to the `var()` substitution must give **exactly** WinRice's processed text (the text before the L5-013 removals). YASB's three rewrites are left out: `#RRGGBBAA`, `-qproperty-` and `url()`. With the texts equal, every L5-013 removal still holds a `var(` in YASB's text, which the harness also checks, so no declaration YASB resolved is removed.
- **Guarantee 3 for CSS:** YASB's full `process()` on each rendered output must equal that output with only three changes: the import replaced by what the colours file leaves (the blank lines its comments and `:root` block were on), the hex-alpha rewrite, and the `-qproperty-` rewrite.
- **The colours file:** the harness writes WinRice's stand-in `yasb_colors.css` (each colour standing for itself) beside each case.
- **Paths:** `isabs` follows Windows' rule on Linux CI, so a rendered `C:/…` folder counts as absolute, as it does for YASB.
- **A BOM:** YASB keeps a BOM in its text, and the harness drops it before comparing. WinRice reads past a BOM, and its output has none.
- **Gallery stylesheets** join the same harness in 8c, with the gallery fetch.
- **PR 25 review fixes:** no Python bytecode is written or committed (`.gitignore`, `sys.dont_write_bytecode`). The new fixture `accept-css-bom-crlf-hex` and floors make sure inputs and outputs include a BOM, CRLF, `#RRGGBBAA`, `-qproperty-`, `@import` and `url(`, so every step the harness patches or expects runs. The `css_processed` doc now says it is set even when the output self-check refuses the file.
- **First run:** 132 cases, 0 differences. The only first-run difference was the import's leftover blank lines, which is part of the import.

## 2026-12-30: M2 step 8a, the PyYAML harness

Reversible details within spec 004 §8 and §10.4.
- **Step 8 has three PRs:** 8a the PyYAML harness and the YAML differentials; 8b YASB's `CSSProcessor`, vendored from the 2.0.9 tag with its MIT notice (the user's choice), and the L5-013 guard; 8c the gallery regression set, which CI fetches at `amnweb/yasb-themes@408a668` (the user's choice).
- **How the harness works:**
  - A cargo test writes a `.yaml` and `.json` pair for every YAML text in the catalogue: fixture inputs L2 accepts, every output, and the `same` differentials.
  - A Python script loads each `.yaml` as YASB does (`open(path, encoding="utf-8")`, then `yaml.safe_load`) and compares it with the `.json`, with strict types.
  - It runs in `core-linux` with PyYAML 6.0.3, installed with `--require-hashes`.
- **The differentials** are raw YAML files with `expected.json` (`same` or a rule id), under `tests/fixtures/differential/yaml/`.
- **What the first run found:**
  - All outputs match.
  - PyYAML keeps an escaped surrogate pair as two code points, while WinRice reads one character. The harness joins pairs before it compares, as Qt's UTF-16 does. This is safe because YASB reads WinRice's output, where the character is one `\U` escape. The spec 004 §8 row is amended.
  - U+2028 and U+0085 inside a plain scalar with an indented continuation are read, and the harness compares them with PyYAML; unindented, the text is a syntax error (L2-002).
- **PR 24 review fixes:** the output pairs carry the model they were written from (not a re-read), rendered outputs and generated packs are paired too, surrogate joining applies only to pack input, floats compare their sign, the differentials must hit exactly their rule, every `same` case must be paired, and pip installs wheels only (no unhashed source build).

## 2026-12-26: M2 step 7e, rendering and `--emit`

Reversible details within spec 004 §7.4 and §11; listed in the PR for the user to check.
- **`pack::render(outputs, me, folder)`** replaces each `${COMPONENT}` and `${COMPONENT:<id>}` with the folder `folder(id)` gives.
  - The folder is written with forward slashes, escaped as a YAML string in the configs and as-is in `styles.css`.
  - A placeholder that isn't one, or an id with no folder, is an error.
  - Spec 005 calls it with the materialized folders.
- **Folders that are refused:** anything other than an absolute drive path, a trailing `/`, `//`, `/*`, a quote, a parenthesis, `$`, `#`, or a control character. YASB reads the rendered text with its regexes again: `//` strips to the end of the line, `url\(…\)` stops at `)`, and `#RRGGBBAA` rewrites. So a UNC state folder can't be used. Spaces and non-ASCII are allowed; a user name like `Şule` becomes `\u015E` in the YAML.
- **For spec 005:** a placeholder in a command string is rendered as a bare path, so a folder with a space splits the command unless the pack quoted the token. L4-026 allows a placeholder after a quote. Spec 005 should decide whether to refuse such folders for components with commands, or to quote them. The same goes for `&` and `^`, which `cmd` reads, and `%`: YASB runs `os.path.expandvars` on some icon paths (`core/utils/icons/sources.py`), which expands `%VAR%`. The renderer lets all three through.
- **PR 22 review fixes (red test first):** L4-026 also refuses a placeholder in a map key, because a key is never a checked place. Rendering leaves the YAML header comment alone, since the pack name in it is not a placeholder.
- **`--emit <dir>`** writes `<id>.with.config.yaml`, `<id>.without.config.yaml` and `<id>.styles.css` for each listed component, rendered with the stand-in `C:/WinRice/packs/<id>`. It uses the fixture file names, so an emitted folder diffs against a fixture's `expected/`. A rejected component writes nothing. Existing files with those names are overwritten.
- **Catalogue check:** every fixture output renders with the stand-in, leaves no placeholder, and the rendered config still reads back.

## 2026-12-26: M2 step 7d, the canonical CSS

Reversible details within spec 004 §7.2 and §7.3; listed in the PR for the user to check.
- **Encoding:** checked in YASB 2.0.9's source, the step §7.2 requires.
  - `config.py` opens `config.yaml` with `open(path, encoding="utf-8")`, and `css_processor.py` opens `styles.css` the same way. That is strict UTF-8, and a BOM is not stripped: it would be a U+FEFF character.
  - So the CSS output may hold non-ASCII and is written without a BOM.
  - An icon in `qproperty-text` is written as the character itself, not as an escape, so the 7a note that Qt may not decode escapes no longer matters.
  - `config.yaml` stays ASCII (§7.1).
- **Step 7 has five PRs:** 7d is the CSS output only; 7e renders the `${COMPONENT}` placeholders and adds `--emit` (§7.4, §11).
- **Form:**
  - Each token is written as the processed text has it, so numbers, idents and `#RRGGBBAA` stay as written.
  - A quoted string is written again by cssparser from its value.
  - A run of whitespace becomes one space. There is a space before `{` and inside a non-empty `{ … }`.
  - One top-level rule per line, and `url("…")` is always quoted.
  - The import goes first when it is kept. The colours stand-in is only a comment and a `:root` block, so nothing of it is left to drop.
- **What is left out:**
  - L5-013 leaves out its declaration, from the first token to the `;` or the block's end.
  - L5-014's blocks are out because the model is taken after YASB's `:root` step.
- **Self-check (guarantees 1 and 2):**
  - The output is read again by L5, with the `url()` targets as the pack wrote them. It must give no finding and the same bytes; otherwise the component is rejected with L5-011 `problem=output`.
  - The writer also refuses `url(` or `${` outside a `url()` target. YASB's `_resolve_urls` regex reads inside strings, and spec 005's rendering would read a placeholder there.
  - The gallery run (73 themes) gives no `problem=output`.
- **L5-006 also refuses** parentheses, `'` and whitespace in a target. YASB's `url\(([\"']?)([^)]+?)\1\)` would cut `url("a)b.png")` short and resolve the cut path. No gallery theme uses these characters.
- **PR 21 review fixes (red test first):**
  - Whitespace is dropped only at the start of a block or a line, which a flag tracks; the last character written may belong to an escape (`.a\( .b`).
  - The self-check also compares the token streams of the model and of the output's model, ignoring only the whitespace the writer leaves out. So a writer change of meaning is caught: `\` before a line break would have become an escaped space.
  - The output is held to the 1 MiB `styles.css` limit (L1-007), as PR 20 did for YAML.
- **For 7e:**
  - Rendering must refuse a folder path that holds `//`, `/*`, a quote or a parenthesis, or a backslash left after the slash rewrite. YASB strips `//…` to the end of the line, so a UNC path would break.
  - YASB's `-qproperty-` and `#RRGGBBAA` regexes can also fire inside strings. §7.2 leaves them to YASB, and step 8's differential harness covers them.

## 2026-12-26: M2 step 7c, details decided while writing the canonical YAML

Reversible details within spec 004 §7.1; listed in the PR for the user to check.
- **Header without a commit:** the line names the pack's English name, its version and the component, each as an escaped YAML string, so a name can't end the comment line. The commit is unknown until packs are fetched (M4); spec 005 can add it when it renders the templates.
- **Layout:** a map inside a sequence starts on the `- ` line (`- "k": "v"`), a sequence inside a sequence too (`- - 1`); a collection under a key goes on the next lines, two spaces in, sequences included. `update_check: false` replaces the pack's value in place, or goes last.
- **Escapes:** `\xXX` only for ASCII control characters and DEL; every non-ASCII character is `\uXXXX` or `\UXXXXXXXX`. Floats use Rust's shortest round-trip text, with `.0` added and the exponent signed (`1.0e+300`). Infinities and NaN can't reach the output (L2-014 refuses them) but have their PyYAML forms.
- **The report carries the outputs** (`outputs.config_with`, `config_without`), so `--json` prints them; `None` for a rejected component. The CSS outputs come in 7d.
- **Catalogue checks:** every output of every fixture (100 now) is ASCII, has one header comment and no other, has `update_check: false`, and reads back through WinRice's front door to the same bytes (guarantees 1, 2, 4). Two fixtures compare their outputs byte for byte (`accept-canonical-yaml`, `strip-customwidget-only-widget`). Still to do in M2: the PyYAML harness (guarantee 3, step 8) and §13's walk of the without-commands output for command keys.

- **PR 20 review fixes (red test first):** a key longer than 1024 characters once quoted is written in the explicit `? key` / `: value` form, because PyYAML and libyaml read simple keys only that far. Each output goes through WinRice's own size limit (L1-007) and YAML front door (L2) again; one that fails rejects the component with that rule and `output=with|without`, because escapes can make the output up to six times the pack's text (guarantee 1). This reuses the existing rule ids instead of adding a rule. `update_check: false` has one owner, L4-002. The catalogue check also asserts that a rejected component has no outputs and any other one has both.

## 2026-12-26: M2 step 7b, details decided while implementing L6

Reversible details within spec 004 §5.8; listed in the PR for the user to check.
- **L6-005 units come from YASB's source, not the schema:** the schema has no unit for `update_interval`. YASB 2.0.9 hands it to a `QTimer` as milliseconds for battery, clock, CPU, GPU, Libre Hardware Monitor, memory, traffic and Wi-Fi, and uses seconds for the other 10 types. Both lists are in `cost.rs`; a test fails when the pinned schema gives `update_interval` to a type in neither. Spec 004 §5.8 corrected to say so. CPU, memory and GPU are counted as milliseconds from their schema bounds (minimum 1,000 or 2,000, maximum 60,000): their workers were not in the source copy read, and the schema minimum means the warning can't fire for them anyway.
- **0 gets no warning:** YASB starts no timer for 0 (`start_timer` needs a positive interval), for `update_interval` and `CustomWidget` `run_interval` alike.
- **L6-002 grouper nesting** counts the outermost grouper as 1, so 4 groupers inside each other pass and 5 fail; one finding, at the deepest grouper. Widget instances are the entries of `widgets`, used or not.
- **L6-004** reads `transition-duration` (every time) and `transition` (the first time of each comma-separated item; the second is the delay), units `ms` and `s` in any case, after `var()` substitution. It runs inside L5's walk and shares its findings cap.
- **L6 on the config runs when L3 passed**, before L4, on the tree after DP.
- **Gallery:** the 73 themes give one L6 finding: a `CustomWidget` `run_interval` of 3,000 ms (warning). No L6 error, before or after the review fixes.
- **PR 19 review (Sonnet, 1 important, 3 nits, all fixed with a failing test first):**
  - L6-002 also counts the widgets YASB builds from the bars. YASB builds one per reference (`widget_builder.py`, `grouper.py`), so a grouper reused 200 times at each of 4 levels passed with 5 entries, though it builds 200^5 widgets. The count saturates. Spec 004 §5.8 now says what "widget instances" counts.
  - A transition time is scaled in f32 (`1.1s` reads as 1100).
  - `run_once: true` gets no L6-005 warning.
  - The CPU, memory and GPU workers are in the source copy (`services/*/..._api.py`) and count milliseconds; the earlier note that they weren't there was wrong.
  - A test now checks each type's unit one by one.

## 2026-12-26: M2 step 7 starts; `:root` blocks follow YASB

- **Decided by the user:** WinRice's CSS output drops a whole `:root { … }` block, as YASB 2.0.9 does, instead of keeping its non-variable declarations (spec 004 §7.2 said they stay). Those declarations never reach Qt under YASB, so keeping them would change how the theme draws, and L5-011 already refuses `:root {` in the output. New L5-014 (`info`) names each one. Spec 004 §5.7 and §7.2 amended.
- **Split (mine, reversible):** step 7 lands in four PRs to keep each small: 7a the L5 loosening (§5.7.1) and L5-014, 7b L6, 7c canonical YAML, 7d canonical CSS, placeholder rendering and `--emit`.
- **7a details (mine, reversible):** L5 now reads declarations: in a `{ … }` block a declaration ends at a top-level `;`, its name is its first token when that is an identifier, and its value is everything after the `:`. L5-013 is one finding per declaration, at its first leftover `var(`, with the property name. A `var(` that came out of a substitution counts the same. The cap: the first 100 findings are listed, an `error` past them rejects the component through the report builder (not as a listed finding), and the cap's L5-012 finding carries `left_out`. L5-008's `text` check reads the value after substitution and escape decoding; `!important` or a second token fails it. L5-014 splits a `:root` body at `;` as YASB's regex does; a part is a variable only when YASB's definition regex reads one at its start.
- **PR 18 review (Sonnet, 3 findings, all fixed with a failing test first):** a test now has a `{` inside a value (a surviving mutant); L5-014 also names a `--` part YASB reads no variable from (`:root{--a: red}` with no `;`); L5-013 names the outer `var(` of nested ones.
- **For 7d (from the review, not verified):** Qt's CSS parser may not decode hex escapes, only drop the backslash. L5-008 judges the decoded value, so the output should write the decoded glyph, not the source `\f000`; check this when writing the CSS output.

## 2026-12-25: Loosen L5 after the gallery run (spec 004 §5.7.1)

- **Decided by the user:** accept the 15 gallery themes refused only for an undefined `var()`, a few `qproperty-` names, or both; and reserve only the 18 system colour names among `--yasb-*`. A declaration with a leftover `var(` is removed (new L5-013, `remove`) rather than kept as text.
- **Why removal and not keep:** the output stays free of unchecked `var(` text (§7.3 guarantee 4). The cost: a shorthand or an overriding declaration may draw differently from YASB; the finding names the declaration.
- **User's condition:** no working declaration may be removed. Guarded by a CI differential against YASB's own `CSSProcessor` and the gallery as a regression set.
- **Reviewed** by an Opus spec reviewer. Its blocker (the 100-findings cap stopped the walk, so a `remove` flood could hide an `expression()`) is fixed: checks always run to the end of the file. It also found the var-in-selector gap, the unverified Qt claim, the build order and missing fixtures; all fixed.
- **Built in step 7** (needs the canonical output).

## 2026-12-25: M2 step 6, details decided while implementing L5
Reversible details within spec 004 §5.7, decided in step 6; listed in the PR for the user to check. YASB 2.0.9's `css_processor.py` was read from the v2.0.9 tag.
- **Encoding (spec 004 §7.2 required step, done):** YASB reads `styles.css`, every `@import`ed file and `config.yaml` with `open(…, encoding="utf-8")` and no `errors=` argument, so they are strict UTF-8; a BOM stays in the text as U+FEFF. The CSS output (step 7) may therefore contain non-ASCII characters. WinRice drops the BOM before reading.
- **YASB's steps are repeated on text:** comment stripping, the import regex, a second strip, `:root` extraction and the 10-pass `var()` resolution run as YASB's regexes do (Python's Unicode `\s`, `re.IGNORECASE` letting `i` match `ı` and `İ`, a dict's insertion order); `cssparser` tokenizes only the result. Each byte keeps its file offset, so findings carry the file's line and column. A variable name that runs into a non-ASCII character (Python's `\w` might take it) is refused as L5-009 `non_ascii_name` instead of guessed.
- **The colours import:** an allowed `@import "yasb_colors.css";` is replaced by a stand-in with YASB's generated shape whose variables stand for themselves, so a pack's own variables resolve to `var(--yasb-…)` and YASB fills them later. Allowed names are the 9 colours YASB writes and their `-rgb` twins. Every import YASB would see must be an at-rule outside any block (L5-002 `hidden` otherwise, which also covers an import written inside a string); other imports are dropped like a missing file and reported.
- **Growth limit:** `var()` substitution stops at 4 MiB (all values together, or the processed text) as L5-012 `expansion`, so chained variables can't grow exponentially.
- **L5-010:** a finding of L5-002, 004, 005, 006, 007 or 008 whose token came out of a `var()` is reported as L5-010 with the original rule in `check`. L5-009, L5-011 and L5-012 keep their own ids.
- **Smaller choices:** L5-007 and L5-008 compare ignoring ASCII case; a lone `var()` is allowed only as `var(--yasb-…)` in lower case with nothing else inside; L5-011 also refuses two adjacent `/` tokens and a comment token (from an unclosed `/*` or a spliced one); L5-006 also refuses `#` in a path and needs the exact case of the file name; a depth or token overflow stops the walk.
- **For step 7 (canonical output), found here:** YASB removes each whole `:root` block, so other declarations in it never reach Qt (spec 004 §7.2 says they stay; the output should follow YASB). The output must keep `#RRGGBBAA` as written (YASB reorders it), drop the stand-in's bytes and write the import back.
- **PR 16 review (Sonnet, 5 findings, all fixed with a failing test first):**
  - `var()` growth is checked while a value is built, so a small file can't build gigabytes first.
  - The file is read with universal newlines as YASB reads it: a lone CR ends a `//` comment.
  - An `@import` or `:root { … }` that forms only after the steps (in a string, through a removed block, a variable or an escape) is L5-011 `import` / `root`, since YASB would act on it in WinRice's output. Spec 004's L5-011 row is amended to say so; the user approved it on 2026-12-25.
  - Scans remember their last answer, so no input within the limits is quadratic. Findings stop at 100 per file.
  - A string or URL cut off by the end of the file is L5-005 `unterminated` (`cssparser` returns it as a whole token).
- **Gallery (2026-12-25):** all 73 themes run through L5 (`docs/research/2026-12-25-gallery-l5.md`): 48 clean, 5 refused at L2-013, 20 with L5 findings, none from a parser bug. The user chose to merge L5 strict as specified and loosen it in a separate step (spec amendment): drop undefined `var()` declarations with a warning, allow the `qproperty-` names the gallery uses, reserve only the 18 system colour names.

## 2026-12-25: L4-023 and L4-032 amended (user left it to me)
The user said to pick; spec 004 §5.6 amended.
- **L4-023:** a secret field may also be empty or keep YASB's default (`"0"` for weather's `api_key`). Neither holds a secret, refusing them only breaks real themes, and L4-024 already allows YASB's defaults.
- **L4-032:** the stricter check of the PR 15 review stays. Strings under `title`, `icon` and `tooltip` keys reach the same rich-text labels as `label*`, and the exact span rule closes tag splicing.

## 2026-12-25: M2 step 5b, details decided while implementing L4-020…032
Reversible details within spec 004 §5.6 and §6, decided in step 5b; listed in the PR for the user to check.
- **L3-005 has no fixture:** with YASB 2.0.9's schema no stripping effect can make a config fail L3 (empty lists are valid, references go with the widget). L3-005 stays implemented and unit-tested with a small schema, outside `RULES`; `strip/strip-customwidget-only-widget` shows a removed `CustomWidget` takes its bar, grouper and `style_adaptive_exclude` references with it, so the stripped bar stays valid.
- **Digest covers removed widgets whole:** an L4-020 entry shows the widget type (or a `CustomWidget`'s `run_cmd`); the digest also hashes the whole widget entry as canonical JSON, so a change to a launcher's list or a monitor's settings asks for consent again (extends §6.1's tuple).
- **High-risk patterns are for command lines:** on `open`, `action`, `widget` and `file` entries only hidden characters count (opening `https://…` is not a download, §6.1 says "in a command").
- **Script placeholders are the component's own:** a command may name `${COMPONENT}/scripts/<file>` (flat, existing) only; `${COMPONENT:<id>}` in a command is refused, since another component's scripts install only with that component's consent. L4-027 looks at flat `.ps1`/`.bat`/`.cmd`/`.vbs` files only (L1 refuses the rest).
- **Kinds and triggers of default-deny widgets:** `CustomWidget` `command`, `timer <ms>` (YASB's default 120000) or `startup` with `run_once`; launchers (`applications`, `launchpad`, `quick_launch`, `vscode`, `komorebi.control`) and `cava` `command`; the rest `widget`, trigger `startup` (launchers `widget-ui`).
- **Field matching:** L4-023 matches the secret key names anywhere under a widget's `options`; L4-024's `host` keeps YASB's default only for `glucose_monitor` (`""`) and `obs` (`localhost`), so any other `host` fails; L4-032 checks every string under a key containing `label` (also `menu_labels` maps). Secrets were strict at first (only `"env"`); relaxed the same day, see the entry above.
- **PR 15 review (Sonnet, 8 findings, all fixed with a failing test first):**
  - Labels: every `<` must open `<span` or `</span`, followed by `>` or a space. This closes tags spliced through YASB's span removal and `< img`.
  - A string with both `{` and `__` is refused.
  - A home item's whole entry is in the digest (`shell`, `args`), and its arguments are shown quoted.
  - `applications` launch commands are their own entries.
  - A removed widget is risk-tagged by all its strings.
  - Strings in a home item's `args` may call a script.
  - `widget-removed` entries name the lists they were taken from.
  - L4-032 also checks `title`, `icon` and `tooltip` keys. The spec now says so (entry above).

## 2026-12-23: L4 callback verbs, from YASB's source

- **Verb lists:** each widget type's verbs come from YASB 2.0.9's `register_callback` calls, read by a subagent (`docs/research/2026-12-23-yasb-callback-verbs.md`, data in `crates/winrice-core/data/yasb-2.0.9/callback-verbs.json`). They replace the coarse list of the 2026-12-02 note.
- **Fixed-code verbs allowed (user):** verbs that run YASB's own fixed code (komorebi layout and `toggle_*` verbs, taskbar `toggle_window`, `open_bin`, `reload_cava`, `refresh`, `clear_notifications`, `reset_data`) need no consent. The pack can't change what they run, and most are YASB's defaults anyway. Destructive and window verbs stay stripped (spec 004 L4-012).
- **Arguments (user):** allowed only in checked shapes (`switch_desktop <integer>`, `update_label <name>` for weather and open_meteo). Any other argument, such as `change_wallpaper <path>` (YASB pastes the path into `run_after` shell commands), strips the callback.
- **Stripping writes `do_nothing`:** an omitted key would bring back YASB's default verb.
- **Step 5 in two PRs:** 5a root keys, callbacks, keybindings, named actions, command list, stripping of those and L3-005; 5b widgets, command items, placeholders, labels and widget removal.

## 2026-12-23: L3 with WinRice's own schema checker; widget entries read as YASB reads them
The user approved these; spec 004 §5.5 amended after an independent spec review (Opus, 7 findings, all applied).
- **Own checker, not a crate:** the pinned `schema.json` uses 15 keywords; the checker supports exactly those and refuses to load anything else, so a YASB bump with a new keyword fails CI. Reasons: exact findings for a widget by its `type`, one schema walk shared with DP, no regex or URL dependencies at the trust boundary. Replaces spec 004 §15 item 17 and the ADR 0010 note of 2026-12-15.
- **Widget entries:** keys other than `type` and `options` are removed (L3-006) and a missing `options` becomes `{}` (L3-007), as YASB's widget builder does, instead of rejecting real themes.
- **YASB's Python validators** (`field_validator`, `model_validator`) aren't in `schema.json`: listed in step 4, turned into L3 rules in a later M2 step before the gallery test. A known gap until then.

## 2026-12-18: Deprecated keys applied as YASB applies them; DP-002 for renames
The user approved the spec 004 change.
- **Why:** YASB v2.0.9's registry (research `2026-12-18-yasb-deprecation.md`) is scoped to pydantic class names, not YAML paths, has two renames (`volume_icons` to `icons`, `maximised` to `maximized`), and never touches a key that is a real field of the model (the global `animation` stays where a model defines it). Matching it by path, or only removing, would drop settings YASB keeps.
- **Rules:** DP-001 removes, DP-002 renames (the old key is dropped if the new one exists). Both walk the typed tree with the pinned `schema.json`, whose `$defs` are the class names; the root counts as `YasbConfig`.
- **When:** after L2, before L3, built in step 4 with `schema.json`; there is no separate step 3b PR.

## 2026-12-18: Baseline missed mutants all closed
- **Done in PRs #7 to #10:** every mutant the baseline missed is now caught by a test, or excluded in `.cargo/mutants.toml` with its reason (7 entries: two serde visitor methods, the `NotEmpty` guard in `undo`, and four `crashed()` guards turned off, each named by function so a new guard is still mutated).
- **Found on the way:** a file named `scripts` at a component's root wasn't reported (now L1-004); dead code removed in `yaml.rs`, `json.rs` and the path matcher in `files.rs`.
- **Left as caught:** 3 timeouts in `observe::keep_occupied` (mutants that make its fixed-point loop endless). A PR that changes those lines would see them fail CI; then the loop gets an explicit bound.
- **Next full run:** at the M2 milestone review, its score recorded there.

## 2026-12-18: Mutation testing in CI; first baseline
- **CI:** the `mutants` job runs `cargo mutants --in-diff` (pinned 27.1.0) on each PR's changes to `winrice-core`, on Windows like the baseline (some mutants are only caught by the real-Win32 contract tests), one job at a time; a surviving mutant or a timeout fails it. The way out is a test, or an exclusion in `.cargo/mutants.toml` with its reason in a comment, so the reason stays next to the code and the next full run doesn't report it again (ai-playbook's rule of the same day, which replaces "a reason in the PR").
- **Not mutated:** `sys/fake.rs` (test code) and `sys/win32.rs` (its tests use the real test registry key, which parallel runs would share; it is covered by the Windows integration tests).
- **Baseline (full run, 27 minutes, 8 jobs):** 1,218 mutants; 565 caught, 159 missed, 11 timeouts, 483 unviable; score 78%. Missed by area: validator 122 (`files.rs` 55, `yaml.rs` 31, `manifest.rs` 20, rest 16), engine 37. List: `docs/reviews/2026-12-18-mutants-baseline-missed.txt`.
- **Plan:** close the missed mutants area by area, one PR each, validator first (it is the trust boundary): `yaml.rs` and `winname`, then `files.rs`, then the other `pack` files, then the engine. Each later full run is recorded in the milestone review.

## 2026-12-18: Quality plan (after the codebase quality score discussion)
The user approved all of these; order and placement are mine.
- **Test strength, systematic:** `cargo-mutants` (mutation testing) and `cargo-llvm-cov` (coverage). Every PR runs `cargo mutants --in-diff` on the changed code in CI; a surviving mutant in `engine` or `pack` needs a test or a written reason in the PR. A full run happens at each milestone boundary, its score recorded in that milestone's review. Next PR, before M2 step 3b.
- **Independent review:** the code review of each PR runs in a fresh subagent that did not write the code (it gets the diff, the spec and `status.md`), never in the author's own context. Milestone reviews add a second reviewer on a different model. The billed cloud review (`/code-review ultra`) is not used: the user's plan is the budget.
- **Security review:** a separate review of the code against ADR 0007's threat model, once at the end of M2 (the validator is the trust boundary) and again before M4 (packs come from the internet).
- **Fuzzing and the 200 ms budget:** stay M2 step 9; the budget is measured in CI.
- **Windows end-to-end tests:** CLI scenarios on CI's Windows runner in temporary folders and the `HKCU\Software\WinRice-Test` key, so part of the VM checks runs on every PR. Done in M2.5 with the engine front door.
- **M2.5 confirmed** (front door, error codes, narrow API, logging). Errors become codes plus arguments, translated by the UI (English and Turkish), as validator findings already are.
- **Documentation drift** is accepted as normal: fixed when found, no extra process.

## 2026-12-18: M2 step 3a, L2 YAML; deprecated keys move to step 3b
- **Built:** `pack::yaml` reads each YASB component's `config.yaml` into a typed tree and runs L2-001 to L2-014 (spec 004 §5.3), each with a fixture and unit tests; the plain-scalar typing is PyYAML 6.0.3's resolver written out by hand (no regex crate), one test case per pattern branch.
- **`libyaml-safer` is vendored** in `vendor/libyaml-safer` (0.3.0, MIT) with the surrogate-pair patch, wired through `[patch.crates-io]` and excluded from the workspace; `PATCHES.md` says what changed and when to drop the copy. Vendoring was chosen over a git fork: the patch is reviewed in this repo's PRs and builds offline.
- **My calls inside the spec:** a plain `=` is refused under L2-014 (PyYAML types it as `tag:yaml.org,2002:value`, which `safe_load` can't build, so YASB would fail to start); a NUL in `config.yaml` also fires L1-009 (the file's content isn't text), which is right, so the fixture expects both.
- **Step 3 split in two PRs:** DP-001 needs YASB's `deprecation.py` registry for v2.0.9, whose entries are scoped to pydantic models (`BarBlurEffect.acrylic`), so it is applied together with L3's model paths: step 3b, right before or with L3.
- **Not checked yet:** the 73 gallery themes against this code (the spike checked the parser and patch idea, not this module). That is the parser-differential corpus of M2's last step.

## 2026-12-18: One shared module for Windows name rules (`winname`)
- **Architecture review finding 5, done:** `winrice_core::winname` (pure) now holds the case folding with Windows' own upcase table, the device names, the segment rules and the 8.3 short-name shape. The engine's key checks and the validator's L1 checks both use it; `sys::fold_case` is a re-export.
- **The engine refused too little:** it accepted `COM0`, `LPT0` and the superscript forms (`COM¹`), which open devices too; a test that failed first shows it now refuses them.
- **Correction to the validator review of the same day:** NTFS does not treat `σ` and `ς` as the same name. Windows' upcase table (generated from `RtlUpcaseUnicodeChar` and checked against real NTFS in `tests/win32_fs.rs`) leaves the final sigma alone. The earlier fix had switched L1-003 to Rust's `to_uppercase`, which over-flagged; it now uses the same table as the engine.

## 2026-12-18: Architecture review decisions, M2.5, and a shorter every-time read
- **The user accepted** the review's top 5 recommendations and the document fixes, approved a core step between M2 and M3, and left the four design questions to me. My calls, with the reasons:
  - **Order:** finding 5 (one shared module for Windows name rules and case folding; the `pack` and `engine` copies already disagree) before M2 step 3, in its own PR; finding 10 (document drift) now; the rest of M2 as planned; then **M2.5 core service** (findings 1, 2, 3's bounds and progress, 6, 7, 9), added to `docs/milestones.md`.
  - **Health check: before the commit.** A failed check rolls back like any failed apply; history only shows states that worked (ADR 0003 note, matches spec 002 F5).
  - **State format:** schema v1 may change in place until the first public preview; then numbered, tested migrations (ADR 0003 note).
  - **Cancel:** only until the first change is written; after that "Can't stop now", and Undo right after (spec 002 F5 item 7). Stopping mid-apply would itself be a rollback, and an MSI install can't be stopped safely.
- **Document fixes:** `CLAUDE.md` says Svelte 5, not React; the CSP's `img-src` is `'self'` only (ADR 0007 §3 forbids `asset:`, and the preview protocol doesn't exist yet); ADR 0009 notes (layout as built, shared pure modules, hand-written property tests, the test registry key); ADR 0003 notes (`first_seen`, health check, state format); milestones (`libyaml-safer`, M2.5); both technical overviews brought to 2026-12-18.
- **Reading cost:** `docs/status.md` (about 2.5 KB) is now the every-time read: phase, rules in force, where to read per area, open items. This log stays the full, append-only history, read per area. The "Where things stand" section above is kept as history and marked superseded.

## 2026-12-18: Branches and PRs; whole-codebase and architecture reviews
- **Workflow (user, 2026-12-18), for this and every project:** nothing goes to `master` directly any more. One branch per milestone step or fix, a PR, a code review of the PR diff, green CI, then merge. Review findings are fixed "red test first". Architecture reviews come at milestone boundaries. The cross-project setup (global instructions, a hook, branch protection notes) is done in ai-playbook.
- **Reviews:** the code that had never been reviewed (engine, sys and CLI changes after the 2026-12-08 review, the VM and Sandbox tools, CI) got a line-level review (`docs/reviews/2026-12-18-post-m1-code-review.md`, 5 findings), and the whole design an architecture review (`docs/reviews/2026-12-18-architecture-review.md`, 13 findings).
- **The 5 code findings are fixed on `fix/post-m1-review`, each with a test that failed first:** (1) start-up cleanup no longer deletes the open transaction's backups before its rollback repairs a half-done replace; (2) a change the rollback can't read (a file over 16 MB, a junction on the way) is kept as a conflict, not "needs repair"; (3) a forward backup left over from a finished replace is no proof of a half-done one, so the user's deletion is kept; (4) 8.3 short names (`WINRIC~1`) are refused in managed paths, so the own-state guard can't be walked around; (5) the VM runner brings back a failed run's results and exits 1 unless `done.txt` says `exit=0 scenario=ok`. The PR review found one more: (3b) an `undone` step's leftover backups proved a half-done replace too; the repair now takes the step's status (`todo`: forward or undo evidence, `done`: undo only, `undone`: none). Fix 5 has no automated test (the tools have none); a VM run of `noop` checked it: the results came back and the runner exited 1. That run found 43 rows of Windows background noise (Store, ContentDeliveryManager, a cached wallpaper), so the `noop` baseline needs more allowlist entries before its exit code means anything (open).
- **Architecture review:** the user accepted the top 5 recommendations and the document fixes, and left the open questions to me; those decisions and the plan for a short core step between M2 and M3 follow in their own entry.

## 2026-12-17: M2 started: report, manifest rules, fixture harness, `winrice validate`
- **Order of work** (one commit or more per step, each with its fixtures): 1. report types, pack tree, manifest (MF); 2. L1 files; 3. L2 YAML (`libyaml-safer` with the surrogate patch) and deprecated keys; 4. L3 schema; 5. L4 commands, the command list and stripping; 6. L5 CSS; 7. L6 and canonical output; 8. parser-differential fixtures and the PyYAML harness in CI; 9. performance and fuzzing.
- **Step 1 done:** `winrice-core::pack` (pure) has the report of spec 004 §2.2 (severities, findings sorted and capped at 1,000, pack and component verdicts), the in-memory pack tree, and MF-001 to MF-012. JSON is read with a strict reader that refuses duplicate keys (serde_json keeps the last one silently). MF-004 runs before MF-003, so a newer format says "update WinRice". The font allowlist is a stand-in list until M3's tool catalogue.
- **Fixtures:** `crates/winrice-core/tests/fixtures/packs/` with an `expected.json` each; `tests/fixtures.rs` compares every report with it and fails when an implemented rule (`pack::RULES`) has no fixture. A deliberately broken expectation was checked to fail. `.gitattributes` keeps fixture bytes exact.
- **CLI:** `winrice validate <dir> [--component <id>] [--json]` runs on any platform and needs no `--state-dir`/`--root` (those became optional and are checked by the engine commands). Exit 0 valid, 1 rejected or error.
- **Not yet:** the published pack-v1 JSON Schema file (MF-003 is the typed reader with unknown keys refused; the schema file comes with the JSON Schema crate in step 4).
- **Step 2 done (L1, 2026-12-18):** L1-001 to L1-012 in `pack/files.rs`. Entries that fail the name checks (L1-002, L1-003) are not placed in the layout, so one bad name gives one finding. Files outside `preview/` and `components/` are listed but never read (the CLI doesn't read their bytes). Generated fixtures live in `tests/generated/mod.rs` and count for coverage; `l1-007-oversize-config` is generated too (no half-megabyte file in the repo). Spec 001 §3's table now drops `.svg`, as approved on 2026-12-15.
- **MF-004 wording (user, 2026-12-18):** the validator gives `schema_version` and `supported`; the UI words it by the update check (update available / up to date / check off or failed), never promising an update it hasn't seen. In spec 001 §9 and spec 004 §5.1.
- **Review of M2 steps 1–2 (2026-12-18), 8 findings, all fixed:** `--component` with an unknown id exited 0; a BOM in `winrice.json` was rejected (now skipped, RFC 8259); the CLI read huge files whole (now capped at the largest limit + 1 byte, `pack::MAX_FILE_BYTES`); the case-collision check folded like `to_lowercase`, not like NTFS (now per-character upper-case); finding order could follow entry order (path and args added to the sort key); the fixture harness skipped component findings of rejected packs; MF-008 said `not_yet` for `>=2.1.0`; a linked `winrice.json` was reported as missing (now L1-001). Also: the `.env` fixture had been git-ignored, which broke CI on 3d2841b; the fixture folder is now excepted in `.gitignore`.

## 2026-12-15: Spec 004 (validator rules and fixtures) approved
- Drafted by one subagent from spec 001 §6, ADRs 0006/0007/0009/0010, spike 5 and the YASB config research: about 75 numbered rules (manifest, L1–L6, deprecated keys), each with an outcome and a fixture; per-component verdicts; two canonical outputs per component (with and without commands); a commands digest so an update asks again only when a command really changes; `winrice validate` (exit 0 valid, 1 rejected or error; no state folder).
- **The user approved all 17 proposed answers** (listed in spec 004 §15). The ones that change earlier text: extra root files like `.gitignore` are ignored with an info instead of rejecting the pack (overrides spec 001 §3's table); SVG is dropped from the allowed assets for v1; L3 uses a JSON Schema crate with YASB's own `schema.json` (note added to ADR 0010); the PyYAML differential harness runs in CI.
- **Required before L5 output:** check in YASB 2.0.9's source which encoding it reads `styles.css` and `config.yaml` with; until then the CSS output refuses non-ASCII.
- Next: M2 implementation, in the order of spec 004.

## 2026-12-14: M1 done condition met in the test VM
- **Scenario** `tools/sandbox/scenarios/m1-cli.ps1` (with `m1-cli.setup.ps1`, which creates the user's files and `HKCU\Software\WinRice-Test` values before the first snapshot): the release CLI plans and applies a desired state that replaces, deletes and creates files and a folder under the test roots in the profile, and changes, deletes and adds registry values plus a subkey; checks all of it; `rollback pristine` + apply; checks the user's files come back byte for byte and the values exactly; `doctor`; then deletes its state folder, as uninstalling WinRice does.
- **Result, two fresh runs from `ready`:** all 18 checks pass, every CLI call exits 0, and the profile and HKCU snapshots show **no difference caused by WinRice** (every row under the test roots and the test key is identical before and after). The remaining differences were Windows' own background work, different in each run, because the checkpoint's clock is four days behind and Windows catches up on timed jobs (OneDrive updater, certificate and web caches, token broker, an Edge BITS download, the Store's update time, WER temp files). They are allowlisted path by path in `allowlist-windows.txt`, after which both runs are CLEAN. Raw results: `tools/sandbox/results/m1-cli-20261214-145102/` and `-145511/` (git-ignored).
- **Tests:** 139 with the crash feature, all pass (crash-at-every-step and the generation property tests included). With the VM run, every part of M1's done condition holds: **M1 is done.**
- **Build change found on the way:** the release CLI didn't start on clean Windows (`STATUS_DLL_NOT_FOUND`, it needed `VCRUNTIME140.dll` from the Visual C++ Redistributable). `.cargo/config.toml` now links the C runtime statically for `x86_64-pc-windows-msvc`, so every binary runs without the redistributable. The Tauri app already did this (`staticVCRuntime`, on by default in tauri-build).
- **CI was red from 2026-12-09 to 2026-12-14, unnoticed:** cargo-deny refused serde 1.0.229 (yanked after it was locked) and clippy `-D warnings` flagged a CLI test helper used only by the crash test. Fixed (serde 1.0.230; the helper is behind the `crash-test` feature); all four jobs green again (23872ba). Check CI after every push.
- **Harness:** `Run-Scenario.ps1` runs an optional `<scenario>.setup.ps1` before the first snapshot; the built CLI goes in `tools/sandbox/bin/` (git-ignored).

## 2026-12-14: M0 spike 2 answered (Mica / Acrylic in Tauri 2)
- Checked by the user on the developer PC. Findings: `docs/research/2026-12-04-m0-spikes.md` §2. Throwaway code: `tools/spikes/mica/`.
- **It confirms ADR 0001's expectation:** Mica, Mica Alt (Tabbed) and Acrylic all work in a Tauri 2 window, switch at runtime, and drag and resize without lag; inactive windows and "transparency effects off" fall back to a solid colour drawn by Windows.
- **The user approved changes 1 and 2 on 2026-12-14; they are applied to ADR 0001 (Decision and Consequences). Item 3 stays open for the UI prototype.**
  1. ADR 0001: replace "not yet verified; checked in the first UI prototype" with "verified 2026-12-14 (M0 spike 2)".
  2. ADR 0001 (or spec 002's visual rules): the page background is transparent only while a backdrop effect is applied; otherwise (Windows 10, the call fails) it is a solid theme colour. Default backdrop: Mica, as spec 002 says.
  3. Open question for the UI prototype (no decision now): native title bar (simple, but drawn in the accent colour above the Mica area) or a custom title bar that blends with Mica (needs `decorations: false` and window permissions, ADR 0007).
- With spikes 1 to 5 answered, M0's spikes are done.

## 2026-12-13: M0 spike 4 answered (UAC for a standard user)
- Run in the test VM with a standard account `stduser` and the administrator `tester`. Findings: `docs/research/2026-12-04-m0-spikes.md` §4.
- **It confirms ADR 0004 §4:** the elevated process runs as the administrator whose credentials were typed, in the user's session; it can read the requesting user's profile, loaded hive (`YASB_CONFIG_HOME`) and processes; a declined prompt gives "canceled by the user" (`ERROR_CANCELLED`) and nothing runs. YASB's first-run files match spec 001 §8.
- **New fact:** a quiet MSI uninstall while YASB runs exits 0 and Restart Manager closes YASB without asking and doesn't restart it.
- **Changes it calls for. The user approved all four on 2026-12-13, and they are applied to ADR 0004 §4 and its consequences:**
  1. ADR 0004 §4, first check: keep "no `yasb.exe` in any session", but correct the reason: the MSI is not blocked, it silently closes the running YASB, including another signed-in user's.
  2. ADR 0004 §4: before starting the elevated step, WinRice stops the user's own YASB as a tracked operation and starts it again afterwards (otherwise the first check always stops the plan when the user's YASB runs).
  3. ADR 0004 §4, standard users: the elevated process takes the requesting user's profile, SID and config folder from the request file and `HKU\<SID>`, never from its own environment or HKCU (they are the administrator's). Its test asserts error 1223 on a declined prompt.
  4. ADR 0004 consequences: "not yet covered" shrinks to a per-user install and a second signed-in user.
- Test passwords for the live VM state were simplified for typing (`tools/vm/out/spike4-passwords.txt`); checkpoints keep the old ones.

## 2026-12-10: M0 spike 3 answered (YASB MSI)
- The user approved downloading `yasb-2.0.8-x64.msi` and `yasb-2.0.9-x64.msi` into the test VM. Both matched GitHub's SHA-256 digests. Findings: `docs/research/2026-12-04-m0-spikes.md` §3.
- **It confirms ADR 0004's MSI path:**
  - per-machine install;
  - stable UpgradeCode, with a new ProductCode per version;
  - silent install, upgrade and uninstall exit 0 with no reboot;
  - no autostart, service, task or HKCU change from the MSI;
  - a clean uninstall of everything the MSI added.
- **Changes it calls for. The user approved all four on 2026-12-10, and they are applied: ADR 0004 §2, §3, §6 and its consequences, and spec 001 §8.** Changes 1 and 2 were refined while reviewing them: the downgrade stays an explicit uninstall plus install, and the ProductCode is found through the UpgradeCode. The PATH row of change 3 was already in spec 001 §8.
  1. **Downgrade guard.** An older YASB MSI run over a newer one silently downgrades (exit 0). WinRice reads the installed version from the Uninstall key, by UpgradeCode, before every `msiexec` call. It runs a downgrade only as the planned switch of ADR 0004 §3, never by accident.
  2. **Uninstall by ProductCode.** `msiexec /x {ProductCode}`, with the code looked up under the Uninstall key, since it differs per version. The registered `UninstallString` opens a dialog.
  3. **Residue contract (spec 001 §8) gains rows:**
     - Machine PATH entry `C:\Program Files\YASB\`: added and removed by the MSI.
     - Windows' own HKCU bookkeeping after an install: `RestartManager`, `UFH\SHC`, `CloudStore` app inventory. Kept by Windows. WinRice never deletes it, and the residue test allowlists it for the "WinRice installed YASB" scenario.
  4. **A new terminal sees YASB on PATH; an already running WinRice doesn't.** The tool adapter calls `yasb.exe` and `yasbc.exe` by full path from the Uninstall key or the Program Files folder, not through PATH.
- **Still open for spike 3's second part:** YASB running during an upgrade or uninstall (Restart Manager, files in use), YASB's first-run files, and a non-elevated install. These fold into spike 4 (UAC) and the M3 tool-adapter work.

## 2026-12-08: Hyper-V test VM replaces Windows Sandbox (user decision)
- **The user decided:** real-system tests (ADR 0009 level 7, the M0 spikes, M1's done condition and every later "in Sandbox" check in `docs/milestones.md`) run in a Hyper-V VM with a clean Windows 11 install, not in Windows Sandbox. Rejected: keep trying to repair the Sandbox.
- **Why:** the Sandbox on the developer PC can't be repaired with the standard steps. It fails to start with 0x80070490. Turning the feature off failed at boot and Windows rolled it back (CBS: `containerai.dll`, Container Installer, 0x80070002 file not found). Its base image folder (`C:\ProgramData\Microsoft\Windows\Containers\BaseImages`) is empty. `DISM /RestoreHealth` and `sfc /scannow` found nothing to repair. The Sandbox builds its image from the host's own Windows files, and this Windows was installed and debloated with WinUtil's MicroWin, which likely removed something it needs. That is not proven: the Sandbox did work on 2026-12-04, and the container folders (`Layers`, `ContainerStorages`, `Dumps`) were last changed on 2026-12-06 around 14:30-14:45, with no Windows update in between (the last one is from 2026-11-16).
- **What the VM gives:**
  - It doesn't depend on the host's debloated files.
  - Checkpoints let a test go back to a clean state when we choose, and a checkpoint with YASB already installed saves reinstalling it for each spike.
  - A second, non-admin account and real UAC prompts work, which ADR 0009 already expected might need a VM.
- **What it costs:** a one-time setup (enable Hyper-V, download a Windows 11 ISO of about 6 GB from Microsoft, install it), and the VM's disk space. The user downloads the ISO.
- **Harness:** `tools/sandbox/` snapshot and diff scripts (`Snapshot.ps1`, `Compare-Snapshot.ps1`, `Run-Scenario.ps1`) are reused inside the VM. `Start-Sandbox.ps1` and the `.wsb` config are replaced by a VM runner when the VM exists. The allowlist of Windows noise has to be measured again in the VM (a new no-op baseline).
- **Development rule unchanged:** real system changes never run on the developer's desktop; "Sandbox" in older entries and documents now means the test VM. ADR 0009 and `docs/milestones.md` carry a note.
- Hyper-V was not installed on the developer PC on 2026-12-08 (no `vmms` service); `vmcompute` is running. The user enabled it that evening and downloaded the Turkish Windows 11 ISO from Microsoft (`software.download.prss.microsoft.com`, checked from the file's download record).
- **VM setup (2026-12-09):** `tools/vm/New-TestVm.ps1`, run once from an elevated shell. Generation 2 VM `WinRice-Test` with Secure Boot, a virtual TPM, 4 CPUs, 8 GB fixed memory, a 100 GB growing disk and the Default Switch. Standard checkpoints (they keep memory) and no automatic checkpoints. An answer file on a second DVD creates the local administrator `tester` and skips the Microsoft account screens, since current Windows 11 setup no longer offers a local account otherwise. Its password is a generated test value in `tools/vm/out/` (git-ignored). Setup still asks for the disk and edition. The answer-file ISO is built with IMAPI2 (built into Windows), checked by mounting it.
- **First try failed (2026-12-09):**
  - Windows Setup of build 26300 ignored the answer file on the second DVD. It was never copied to `C:\Windows\Panther`, and the account screen asked for a Microsoft account.
  - Workaround for that VM: on the account screen, press Shift+F10, then run `sysprep /oobe /reboot /unattend:<dvd>:\autounattend.xml`. This created `tester` and skipped the Microsoft account screens, but setup still showed the local account screen, because the answer file lacked `HideLocalAccountScreen` (added to the script on 2026-12-10). On that VM, `tester` was deleted and created again on that screen, with the same password.
  - The script was changed on 2026-12-10 to skip Windows Setup, which is the usual way lab VMs are built:
    - It applies the Windows 11 Pro image from the ISO straight to a GPT virtual disk (`Expand-WindowsImage`, `bcdboot`).
    - It puts the answer file at `Windows\Panther\unattend.xml`, which Windows reads at first start.
  - Not run yet: the disk and Hyper-V steps need elevation. The answer-file part and the script's syntax were checked.
- **VM ready (2026-12-10):**
  - `WinRice-Test` runs Windows 11 Pro 26300.10248 (Turkish), signed in as `tester`. A Standard checkpoint named `clean` was taken at the first desktop.
  - The user added their account to Hyper-V Administrators (SID `S-1-5-32-578`; the group name is localized, "Hyper-V Yöneticileri" on Turkish Windows). Claude's non-elevated shell can now manage the VM: checkpoints, start and stop.
  - Claude can run commands inside the VM with PowerShell Direct (`Invoke-Command -VMName WinRice-Test`, `tester` credentials from `tools/vm/out/`). Checked: the VM has PowerShell 5.1, winget and internet access (github.com:443).
  - Unlike the Sandbox, the VM has winget (compare review finding I20), so the winget path can be tested there too.
  - The Guest Service Interface integration (needed for `Copy-VMFile`) is off. Files go in with `Copy-Item -ToSession` over PowerShell Direct instead.
- **Harness in the VM (2026-12-10):**
  - `tools/vm/Invoke-VmScenario.ps1` replaces `Start-Sandbox.ps1`. It restores a checkpoint, copies `tools/sandbox` into the VM, runs `Run-Scenario.ps1` over PowerShell Direct, and copies the results back to `tools/sandbox/results/<scenario>-<time>/`. No clicks are needed.
  - **First no-op run, from `clean`: 214 differences.**
    - 63 were a harness bug. The snapshot took file sizes from the folder listing, which NTFS updates late for files a program holds open, so the same content showed two sizes. `Snapshot.ps1` now reads the size from the opened file.
    - The rest was first-logon work: Store updates of Paint and App Installer, a new Xbox TCUI package, caches, Edge and OneDrive.
  - **`tools/vm/Prepare-TestVm.ps1`** builds a quieter checkpoint, `ready`, from `clean`. It turns off automatic Store and Windows updates (HKLM policies, which WinRice never touches and the tests don't diff) and leaves the VM idle for 15 minutes before taking the checkpoint. Scenarios start from `ready`.
  - **Second no-op run, from `ready`: 6 differences.** Edge rewrote `BrowserMetrics-*.pma` and OneDrive appended to its logs. Both are allowlisted with narrow patterns in `allowlist-windows.txt`.
  - **The VM runs only while it is used (user, 2026-12-12).** It had been starting with the PC, because Hyper-V's default `AutomaticStartAction` is "start if it was running", and it was using 8 GB of RAM. Autostart is now off (`Nothing`, also in `New-TestVm.ps1`). `Invoke-VmScenario.ps1` and `Prepare-TestVm.ps1` turn the VM off when they finish, which loses nothing since every run restores a checkpoint. A manual session is started from Hyper-V Manager or with `vmconnect`, and the VM is saved or turned off afterwards.
  - **Third no-op run, from `ready`: clean.** 0 unexpected differences and 6 allowed, the same six as the second run. This is the new no-op baseline, and it unblocks spikes 3 (YASB MSI; the download needs the user's go-ahead) and 4 (UAC), as well as M1's done condition.

## 2026-12-08: Folders and keys with foreign content are kept (user decision)
- **The user decided (option A of two):** a folder or registry key WinRice would remove (for example `%APPDATA%\yasb`, which WinRice created) but which now holds things WinRice doesn't manage, such as YASB's logs, is kept and reported in the plan with what is in it. Everything else still goes back. Rejected: refusing the whole restore until the user clears the folder.
- **Why:** before this, such a folder made every restore to "as before WinRice" fail and roll back, so the main "go back" promise broke for an ordinary YASB setup (review finding 6). Keeping it deletes nothing of the user's, and the plan shows what stays.
- **Rollback too:** undoing a folder or key WinRice created that now holds kept user content is a kept change, not a failure (found while fixing review finding 16).
- **Built:** `Registry::list_key` (subkeys and value names; fake and Win32, with a contract test), `observe::keep_occupied` and `history::plan_to`, used by `plan_restore` and the CLI's `plan`; the CLI prints the kept folders and keys (`kept` in `--json`). Spec 003 section 4 states the rule. Test: `a_folder_with_foreign_files_is_kept_and_reported`.

## 2026-12-08: An apply describes everything WinRice manages
- **Follows from the restore decision of the same day (user-approved):** a desired state is complete. Applying it sets every resource WinRice manages or has managed that the desired state doesn't list back to its first-seen state, the same rule a restore uses (`history::apply_target`). Switching from one rice to another therefore removes the first one's files, and each generation is a full snapshot that matches the disk, as spec 003 section 2 requires. Before this, an apply left the old files on disk, unwatched, and restoring the current point would have deleted them (review finding 5).
- **Test:** `an_apply_removes_what_the_new_desired_state_drops`.

## 2026-12-08: Code review of the M1 engine and CLI
- **How:** one subagent reviewed `git diff 4fdf575..HEAD -- crates` (transactions, recovery, history, restore, CLI) against spec 003 and the recorded decisions, from six angles (logic, crash ordering, spec conformance, cross-module contracts, CLI guards, test gaps). Findings 1–5 were reproduced (fake system, or the built CLI on scratch folders). Report: `docs/reviews/2026-12-08-m1-code-review.md`.
- **Result:** 1 critical, 5 important, 11 minor (the last groups eight test gaps). Critical: a crash in the middle of `ReplaceFileW` followed by recovery leaves the user's file deleted and records it as the user's change.
- **Fixed the same day, one at a time:** 16 of 17, each with a test that failed before its fix (resolutions under each finding in the report). Finding 14 (registry links) is deferred to spec 005 as Open item 9. Two related changes came out of it: an apply describes everything WinRice manages, and folders or keys with foreign content are kept (both entries above). 138 tests (139 with the crash feature).
- **Was next:** fix them one at a time, verifying each while fixing, as with the 2026-12-07 review. The Sandbox is still broken (0x80070490 after a restart); the user will toggle the Windows Sandbox feature at the computer.

## 2026-12-08: Developer CLI (`winrice`)
- **Built:** the M1 developer CLI in `crates/winrice-cli` as spec 003 section 11 describes, with these details settled while building it:
  - `--root <dir>` holds the three test roots `Profile`, `RoamingAppData` and `LocalAppData`; the CLI creates them. It refuses a root, root folder or state folder that is or contains the real `USERPROFILE`, `APPDATA` or `LOCALAPPDATA`, that reaches the real state folder, or where the root folders and the state folder overlap. Paths are compared as Windows resolves them (junctions, 8.3 names, `\\?\` prefixes, letter case), before anything is created (corrected after review finding 4).
  - The desired-state file is JSON: `{"resources": [{"key", "absent", "from", "type", "value"}]}`; `from` is a file path relative to the JSON file. Registry keys must be under `HKCU\Software\WinRice-Test` in M1.
  - `plan` and `rollback` save the plan under `<state>\plans\<id>.json`; `apply <id> --hash <hash>` rebuilds the plan from the current system and refuses if its hash differs from the one given (the plan the user saw is the plan that runs). After a commit it prunes with the retention setting.
  - `rollback pristine` restores "as before WinRice".
  - Exit codes: 0 done, 1 error or refused, 3 the apply failed and was rolled back, 4 needs repair.
  - `--crash-after <n>` exists only with the `crash-test` cargo feature; taking the state lock is not counted as a call.
- **Tests:** the CLI runs as a separate process against a temp folder and a test registry key: plan, apply, a wrong hash, a manual edit noticed at the next start, rollback to "as before WinRice" (the tree and registry come back exactly), forward to the manual-changes point, history and doctor. A crash test kills `apply` at every one of its system calls in turn and checks the next start rolls it back to exactly the start. CI runs it with the feature. 118 tests (119 with the crash feature).

## 2026-12-08: Restoring a point; first-seen states; Reddit access dropped
- **The user decided:** restoring generation N puts every resource WinRice manages, or has managed, that N doesn't list back to how it was before WinRice first touched it (the proposal in the entry below). Restoring "as before WinRice" puts everything back to that state: the zero-residue promise.
- **Built:** a `first_seen(resource_key, state)` table in schema v1 (changed in place; nothing has shipped). The first commit that manages a key records the key's `before` (or its unchanged state), and so do "kept changes" and "keep things as they are" for the keys of their journal. Pruning keeps the blobs first-seen states refer to. `history::restore_target(seq)` = first-seen states overlaid with N's entries (`None` = as before WinRice); `plan_restore` captures the system and builds the plan, which is applied with `GenKind::Restore` and `target_seq`. The caller runs the drift check first (spec 003 §8). Implemented as a table rather than a growing baseline generation (the proposal's wording): simpler, and a generation stays an immutable snapshot.
- **Tests:** restoring an older point removes a file installed later and gives back exactly that point's files; restoring "as before WinRice" gives back the untouched system byte for byte, and planning it again is empty; the randomized history now also restores random points and "as before WinRice" and checks the result each time. 116 tests.
- **Reddit access dropped (user, 2026-12-08):** Reddit's Data API approval is too much effort for now. The ai-playbook session records what it found in ai-playbook's own decision log.

## 2026-12-07: Drift, retention and pruning
- **The user approved** the conflict rule of spec 003 §7 (a conflict keeps the user's version and never blocks).
- **Built:** `engine::history::check_drift` compares the active generation with the system and records differences as a drift generation (`history.manualChanges`), storing contents first. A drift point right after such a point replaces it (merge), unless it is pinned; "kept as is" and "kept changes" points are never merged away, so the user still sees them. `kept`/`prune`: retention per spec 003 §10 with `settings.retention` (default 30), then every blob no remaining generation or unfinished transaction refers to is deleted, plus store strays (temp files of interrupted puts). `set_pinned`, `generations` (history list).
- **Choices made in implementation:**
  - "Every drift generation between kept ones" is read as: a drift point is kept when the nearest older non-drift point is kept (it records manual changes on top of that point), or when there is none.
  - "The previous generation" is the one just before the active one by number, whatever its kind.
  - Blob reachability is computed from the generation entries and open journals, not from the `blobs` table, which stays unused for now (candidate for the size display in Settings).
  - `tracked = false` currently means "couldn't be read"; the drift check reads such an entry again and tracks it once readable. Spec 005's permanent exclusions (the YASB-managed wallpaper) will need their own marker.
- **Decided 2026-12-08 (entry above), was open:** what restoring generation N does with a resource WinRice started managing after N. N's snapshot doesn't list it, and a plan only touches listed keys, so a plain restore would leave a theme file installed later in place. Proposal: when an apply manages a key for the first time, record the state it had before (already read and stored by the pre-check) as that key's **first-seen state**, in a new baseline generation that only grows; restoring N then uses N's entries plus the first-seen state of every other managed key. That makes "restore the baseline" mean exactly "as before WinRice touched anything".
- **Tests:** drift recorded, merged, pinned points kept; an unreadable entry is tracked again once readable; the retention rule on a hand-built history; pruning removes exactly the unreachable points, blobs and strays; a randomized history (8 seeds × 60 operations of apply, restore, manual edit, drift check and prune) keeps the invariants of spec 003 §12. 115 tests.

## 2026-12-07: Recovery and "keep things as they are"
- **Built:** `engine::recovery::recover` runs on every start under the state lock: it deletes temp files earlier runs had to leave (app ledger), then rolls back an unfinished transaction with `txn::roll_back`, counting failed attempts in `retries`. `needs_repair` returns the open transaction, its retry count and the reason per resource. `keep_as_is` reads every resource the transaction touches plus the active generation's, stores their contents, and in one SQLite transaction records a drift generation (`history.keptAsIs`), makes it active and closes the journal (`rolled_back`, resolution `keep_as_is`); nothing on the system changes except temp files. A resource it can't read keeps its last known state with `tracked = false`.
- **Spec 003 §7 clarified (approved by the user, 2026-12-07):** the approved text listed a conflict as a `needs_repair` cause and also said recovery keeps the user's content and records it as drift. Implemented: a conflict never blocks. The user's version is kept and stored, the step's undo is skipped with the reason on the step, the rollback continues, and the kept resources become a drift generation (`history.keptChanges`). Only failures to act (a file locked for good, a folder that isn't empty) set `needs_repair`. Reason: blocking the user over their own edit gives them nothing to fix, and the spec's promise is that nothing they did is lost. The same rule applies to the rollback after a failed apply.
- **Tests:** crash during recovery at every call (for three apply crash points) ends at exactly the start after the next recovery, and a third run is a no-op; a file edited between crash and start is kept and recorded; retries count up; keep-as-is changes nothing on disk and records exactly what is there; an unreadable file is recorded untracked; held temp files are removed at a later start. 110 tests.

## 2026-12-07: Transactions: apply, rollback, commit
- **Built:** `engine::step` runs one step (compare-and-swap, act, read back) and is safe to replay: a resource already at `after` counts as done. `engine::txn::apply` checks the shown hash, refuses while a transaction is open, re-reads every `before` and stores its content, writes the journal in one SQLite transaction, runs the steps, and commits the generation, `active` and the journal in one SQLite transaction. `engine::txn::roll_back` reads the system instead of trusting step statuses (at `after`: undo; at `before`: nothing to do; else conflict), so the same function serves a failed apply now and recovery later.
- **Choices made in implementation (within spec 003):**
  - A rollback stops at the first undo that fails and sets `needs_repair`, with the reason on that step; the steps before it are left for the next attempt (undoing out of order could fail anyway, for example a folder that still has a file in it).
  - Undo passes use their own temp names, `.<name>.wr-<txn>-<idx>u.tmp/.old`, so every temp file a transaction can leave is known by name and deleted, also before undoing (a leftover temp would keep a folder from being removed). A temp file that can't be deleted goes into the app ledger.
  - A half-done replace (`ReplaceIncomplete`) is repaired inside the step: `before` is written back from the store, so the step fails cleanly instead of leaving the file missing.
  - In the fake system, a simulated crash makes the engine stop recording anything, like a dead process.
- **Not done yet:** the free-disk-space pre-check of spec 003 §6 step 4 (the `Fs` trait has no free-space call; a full disk now fails the step, which is rolled back); the `blobs` table is not filled yet (comes with pruning); start-up recovery, retries and "keep things as they are" (next piece).
- **Tests:** every step kind runs, replays, undoes and replays its undo; conflicts change nothing; a crash at each of an apply's 85 calls, before and after its effect, always rolls back to exactly the start (or leaves exactly the target when it hit after the commit); a real-system test applies and restores a temp folder and an HKCU test key byte for byte. 104 tests.

## 2026-12-07: M1 continues while the M0 leftovers wait; current-state reading and the state lock
- **The user decided:** M1 work goes on, since none of the open M0 items blocks it. They wait for their own blocker: the Sandbox no-op baseline and spikes 3 (YASB MSI) and 4 (UAC) need Windows Sandbox (Open 8), spike 2 (Mica) needs the user at the window. All of them must be done before M1 closes (its done condition is a Sandbox run).
- **Sandbox (Open 8), what we know:** a restart is a guess, not a known fix. 0x80070490 is a generic "element not found"; the event logs show no Sandbox or Hyper-V compute errors, and the container services (`CmService`, `vmcompute`, `hns`) run. Order of attempts: restart; then turn the Windows Sandbox feature off and on (two restarts); then check `Microsoft-Windows-Hyper-V-Compute` logs and feature states from an elevated shell.
- **Built:** `engine::observe` reads what a resource holds now (`observe`, `read_state`) and `capture` saves file contents into the store before returning the snapshot (spec 003 §5.2). Something WinRice doesn't manage under a key (a folder where a file belongs, a link, an unsupported registry type) is the new error `EngineError::Foreign`, which CAS and recovery will treat as a conflict. `engine::lock::StateLock` takes `<state>\lock` through the new `Fs::hold`, a file held open with no sharing: a second WinRice gets `EngineError::Busy` at once, and Windows releases the lock when the process ends, so a crash never leaves a stale lock. The fake models holds, and a contract check runs on both.

## 2026-12-07: M0 spike 5 answered; YAML parser is now libyaml-safer (ADR 0010 amended)
- `saphyr-parser` refused 67 of YASB's 73 gallery configs: Nerd Font icons written as surrogate-pair escapes, and flow lists closed at the key's indentation. `libyaml-safer` reads all 73 once surrogate pairs are decoded, with values identical to PyYAML. The user approved the change.
- Surrogate pairs are decoded in a small patch to `libyaml-safer`'s escape decoder, offered upstream. The tree builder caps depth and refuses duplicate keys. `cssparser` stays: it tokenizes all 73 stylesheets. Details: `docs/research/2026-12-04-m0-spikes.md` §5.
- Reddit: the user doesn't want to paste threads by hand and wants the web researcher to reach Reddit. That is an AI-setup question for ai-playbook's decision log.

## 2026-12-07: YASB 2 first, the public preview's framing, back to M0
The user decided:
- **YASB 2 first, YASB 3 later.** YASB 3 is unlikely to be stable before WinRice's first public preview, so v1 targets YASB 2 (`config.yaml`, `styles.css`) as specified. YASB 3 support (QML themes, which can run JavaScript, so a new validator design) is added once YASB 3 is stable; until then the tool adapter must stay separate from the engine so YASB 3 is an addition, not a rewrite. Migrating a user's setup from YASB 2 to 3 is a possible later feature.
- **Show it to the YASB community when it really works**, not before: when YASB's own example themes install, switch, change and remove cleanly and backups work, tested by the user. The post says what it is and that only the author has tested it, and asks people to open issues with their log file. This is the first public preview of M6, so "copy diagnostic info" (vision) must make that easy.
- **Monetization research waits** until the first public preview.
- **The Linux CI job stays** (fuzzing needs a Unix-like system; ADR 0009).
- **Back to M0 before more M1.** M1 had been started with M0 spikes open (entry "M1 started", 2026-12-04); the user wants M0 finished first. Order: spike 5 (YAML and CSS parsers, no blockers), then fix Windows Sandbox (Open 8) and run the no-op baseline, spikes 3 and 4 in the Sandbox (spike 3 downloads YASB there: needs the user's go-ahead), spike 2 (Mica) with the user looking at the window.
- **UI/UX is a red line.** The user wants a modern, simple, instantly clear UI and knows they can't see the problems in their own work. Plan: before M5, design with tools that critique as well as create (Anthropic's Design and frontend-design plugins were offered), review every screen against heuristics and accessibility, compare 2–3 directions, and test with people other than the user before the preview.
- **Still open:** the name (another `winrice` repository exists; see the entry below); Reddit is blocked for every tool here (the in-app browser refuses it by policy, web fetches are refused), so Reddit research needs the user's own Chrome through Claude in Chrome, or the user pasting threads.

## 2026-12-07: Demand and competitor research (findings; decisions pending)
Report: `docs/research/2026-12-07-demand-and-competitors.md` (one web-research agent; Reddit was unreachable, so subreddit data is missing). Two claims were checked by hand before writing this.
- **Demand:** high for the hobby (YASB about 5.9k stars, 53 contributors, about 957 Discord members; Seelen UI 18.8k stars; Rainmeter about 94M release downloads). Demand for a safe manager is plausible but unproven: users report themes they can't uninstall and failing theme installs, but no one explicitly asks for a manager with rollback. Confidence medium-low.
- **YASB 3 (verified: QML files on `main`, YASB 2 moved to a `v2` branch with critical fixes only):** a Qt Quick rewrite announced 2026-12-01 (discussion #1273). Bar, widgets, themes and layouts become QML files, and YASB 3 can't read a YASB 2 `config.yaml`. No stable release yet. Spec 001 and ADR 0004 are built on YASB 2's `config.yaml` and `styles.css`, and QML can run JavaScript, so the command-stripping validator of spec 001 does not carry over as is. This is the largest strategic risk, and also an opportunity: backing up and migrating across the 2-to-3 jump is a concrete need.
- **Competitors:**
  - `riceverse-apps/winrice` (verified): the same name, stack (Tauri 2, Rust) and promise ("every change backed up and reversible"); 0 stars; created 2026-10-23, last push 2026-11-07.
  - `ayokiru/winrice` (verified): a Rust CLI with rollback for the Windows look; 0 stars; last push 2026-11-06.
  - OttoRice is dead (last push 2026-08-25).
  - Nobody has validated the idea yet.
- **Open, for the user to decide (not blocking M1, which is tool-neutral):** (a) target YASB 2, YASB 3, or both, and when to revise spec 001/ADR 0004; (b) keep the name WinRice or rename before the first public preview; (c) when to show the idea to the YASB community (Discord, discussions) for early feedback.

## 2026-12-07: Code review of M0/M1 and its fixes
- **How:** the built-in `code-review` at high effort (four angles, one pass, no separate verify pass) over `winrice-core`, the Sandbox harness and CI; ten findings. The user chose not to run the billed cloud `/code-review ultra`, and asked that each finding be verified while fixing it, one at a time, because that gives better fixes than one big change.
- **Fixed, each verified first (commits 4a357c3 … 19f9072):**
  1. `Fs::replace` takes a backup path, journaled with the temp name (spec 003 §3.2). Without one, `ReplaceFileW` failures delete the old file (1176) or hide it (1177). New error `ReplaceIncomplete` when 1177 can't be moved back.
  2. Raw Win32 file calls use verbatim `\\?\` paths (over 260 characters).
  3. Sandbox snapshot walks folders itself: links recorded and never followed, unreadable folders recorded (`E` rows), files held open hashed with full sharing, exclusive ones by last write time; the diff is case-sensitive.
  4. `journal.target_seq` is `ON DELETE SET NULL`; a trigger keeps the target of a `pending`/`needs_repair` row. Schema v1 changed in place (nothing shipped).
  5. `Roots::resolve(fs, path)` refuses a link in any folder between the known folder and the target; the known folder itself is trusted (folder redirection). The text-only join is `Roots::join`.
  6. `tests/fs_contract.rs` and `tests/registry_contract.rs`: one contract run against the fake and real Windows. The fake models read-only files.
  7. The store hashes an existing blob before trusting it and repairs it.
  8. Names fold with Windows' own upcase table (`sys::fold_case`, generated by `tools/upcase/New-UpcaseTable.ps1` from `RtlUpcaseUnicodeChar`, 973 mappings). Rust's rules differ in about 250 characters, including the Turkish dotless `ı`, which Windows leaves alone.
  9. (with 3) case-sensitive diff; locked files no longer hide content changes.
  10. CI job `core-linux` (clippy and tests of `winrice-core` on Ubuntu), as ADR 0009 says; it found a separator assumption in a test on its first run.
- **Open:** the Sandbox no-op baseline has not been re-run with the new snapshot. Windows Sandbox failed to start twice on 2026-12-07 with 0x80070490 ("element not found"; no reboot was pending). The snapshot was checked locally in Windows PowerShell 5.1 (junction, unreadable folder, case rename, held file). Files no program can open, such as the registry hive, are now recorded by last write time, so the next baseline may need narrow allowlist entries; add them from that run, not by guessing.
- **Found while verifying:** `RegSetValueExW` appends a NUL to unterminated string data, deciding by memory past the buffer (a raw-bytes test failed about one run in four). Registry values are now written and read with `NtSetValueKey`/`NtQueryValueKey`, which store exactly the given bytes.

## 2026-12-06: Resource keys and plans
- `engine::resource`:
  - Keys `dir:`, `file:`, `regkey:HKCU\…`, `regval:HKCU\…|name`, with the known-folder tokens of spec 003 §3.1.
  - Each path part is checked: no `.`/`..`, no characters Windows refuses (`:` excludes alternate streams), no trailing dot or space, no device names (`CON`, `NUL`, `COM1`…).
  - Equality and order are case-insensitive.
  - States serialize to compact text for the database.
- `engine::plan`:
  - A plan covers only the target snapshot's keys; anything else is unmanaged and untouched.
  - The order is fixed by kind and depth (writes before removals; parents first on create, children first on remove).
  - A target that keeps something inside a parent it marks absent is refused.
  - Every step has an exact inverse.
  - The plan hash is SHA-256 over a versioned canonical text of the steps.

## 2026-12-06: Demand and the risks of the approach (discussed, nothing changed yet)
The user asked whether people will want WinRice, why nobody built it before, why tools like YASB use config files, and whether our approach has a weak spot. My answer, without new research:
- **Why config files:** these tools are built by power users for power users. Text config costs the author nothing to build, and it can be shared, versioned and diffed (the Linux dotfiles culture). A GUI is a second product to maintain.
- **Why nobody built it:**
  - Windows ricing is a small, fragmented niche: each tool has its own format and changes often.
  - Safe rollback is hard and invisible work.
  - There is no money in it.
  - The enthusiasts who rice today are the people least bothered by editing files.
  - Linux theme suites (HyDE, end-4, ML4W) show the difficulty: their uninstall is best effort.
  - Attempts exist: OttoRice (2026, inactive) and YASB Themes Manager (one tool only). Rainmeter's one-click skin installer (`.rmskin`) shows that packaging customization raises adoption on Windows.
- **Demand is unproven.** WinRice's audience is people who want the look without the tinkering. That audience is larger than today's ricers but harder to reach, and the safety value is invisible until something breaks.
- **Risks of the approach, and how the design already answers them:**
  1. YASB changes its config format, or adds its own theme manager. The YASB version is pinned (ADR 0004); the adapter is per tool and per version; the gallery import (M7) is a large regression set.
  2. Stripping commands breaks themes whose buttons launch apps: they look right but some widgets do nothing. The consent path ("install with commands") exists for this; how often it happens is measured in M7.
  3. The canonical YAML/CSS output drops comments and formatting. That's acceptable for installed copies; the pack itself stays untouched in the store.
  4. Single-tool dependency. Slots and adapters are tool-agnostic; v1 ships YASB only.
  5. Windows shell changes (taskbar, 24H2+). These are covered by the Sandbox end-to-end runs per release.
  6. Maintainer time. Scope is kept tight; v1 is YASB, wallpaper and fonts.
- **Proposed, not started:**
  - A demand check: signals such as YASB's growth, Windows posts on r/desktops and r/unixporn, Rainmeter's numbers, and what people ask for in YASB's issues and Discord.
  - Testing the idea early by showing the prototype to the YASB community, before M5 rather than at the M6 preview.
- **Note:** the competitor research file `docs/research/2026-12-02-competitors.md` named above and in `vision.md` was dropped on purpose earlier (user, 2026-12-06: it had been discarded). It is not a gap. Its summary in this log and in the vision is what remains.

## 2026-12-06: State database schema v1 and the blob store
- `engine::db`: schema v1 as in spec 003 §5.1, with three clarifications written into the spec: the journal carries the kind and label of the generation it will create (`gen_*`), journal steps carry a `reason` for "needs repair", and `seq`/`txn` use `AUTOINCREMENT` so numbers are never reused. All tables `STRICT` with `CHECK` constraints; WAL and `synchronous=FULL` verified at open; a newer schema is refused and never modified.
- `engine::store`: blobs at `<state>\store\<2 hex>\<64 hex>`, written to `<hash>.tmp`, flushed, renamed; reads re-check the hash; 16 MB cap; `scan` lists blobs and stray files for pruning. A test crashes a put at every system call, before and after its effect, and checks the blob is whole or absent and a retry always succeeds.
- Libraries added: `rusqlite` (bundled SQLite) and `sha2`.

## 2026-12-06: OneDrive tests stay open; technical overview added
- The user removed OneDrive from the development PC and doesn't want it for now. Testing real OneDrive in the Sandbox would need a Microsoft account sign-in there, so the OneDrive placeholder tests stay open. Possible later route without OneDrive: a test-only cloud provider built on the Cloud Files API (the API OneDrive uses), run in the Sandbox.
- `docs/technical-overview.md`: a map of what is done and what is left, at a mid technical level (user request). Keep it current at milestone ends.

## 2026-12-06: `sys` layer finished: ACLs kept on replace, real HKCU registry
- **Replace keeps the target's file identity:** an existing target is replaced with `ReplaceFileW` (no backup name), which copies its ACL and attributes onto the new content; `MoveFileExW` is used only when the target doesn't exist. Measured: a plain move drops an explicit ACL entry; `ReplaceFileW` keeps it and the hidden attribute (tests `replace_keeps_*`). This settles the open choice in ADR 0003 §6. Its failure codes (1175, 1176) leave both files under their own names and go through the same held-file probe.
- **Registry through `windows-sys`, not `windows-registry`:** the wrapper only offers `remove_tree` (deletes a whole subtree; spec 003 deletes a key only when empty) and its debug build panics on string data without a final NUL, which WinRice must store raw. `WinRegistry` opens the parent and creates exactly one level, deletes with `RegDeleteKeyW` after checking for subkeys and values, and reads and writes raw bytes, never expanded.
- Registry tests run only under `HKCU\Software\WinRice-Test` (spec 003 §9) and remove their keys, including the shared parent.
- Not covered by an automatic test: OneDrive placeholders (needs a OneDrive account on the test machine); the error mapping for them is in place and they get a manual check in Sandbox or on a PC with OneDrive.

## 2026-12-04: M1 started: the `sys` layer
- M1 started with M0's YASB MSI and standard-user UAC spikes still open: they feed spec 005 (M3), not the engine. The MSI spike downloads YASB inside the Sandbox and is done with the user's go-ahead.
- `winrice-core::sys`: `Fs`, `Registry` (HKCU only: `HkcuKey` can't name another hive) and `Clock` traits, one system operation per method; `FakeSystem` implements all three, counts every call, crashes at call k before or after its effect, injects errors per path or key (n times or for good) and snapshots its state; `with_retry` for sharing violations (10 s budget, 50 ms doubling to 1 s, waits counted rather than read from the clock).
- Win32 bindings: Microsoft's `windows-sys` (raw, light), `unsafe` only in `sys::win32`. `windows-registry` is the planned choice for the real `Registry`.
- **Measured on Windows:** renaming over or deleting a file that another program holds open without delete sharing fails with ACCESS_DENIED, not SHARING_VIOLATION. Without handling, an antivirus scan would look like a permission error and skip the retry. `sys::win32` now probes each file with a delete-access open: a sharing violation there is reported as `SharingViolation` (retried), anything else stays `AccessDenied`.
- **Read-only files are respected:** `std::fs::remove_file` deletes read-only files on Windows; WinRice uses `DeleteFileW`, which refuses them, matching `MoveFileExW`. A user who made a file read-only meant to protect it.
- Still open in the `sys` slice: ACL preservation on replace (spec 003 §3.2; MoveFileExW gives the new file the temp file's inherited ACL), the real `Registry`, OneDrive placeholder test.

## 2026-12-04: Sandbox baseline clean; harness waits for logon to settle
- The user enabled AMD-V in the firmware and the Windows Sandbox feature. No-op runs (`docs/research/2026-12-04-m0-spikes.md` §6): 101 differences when the first snapshot is taken at logon, 1 after a 120-second wait, 0 with one allowlist line (the HKCU hive's transaction log).
- Rule: the harness waits for logon noise instead of allowlisting it; nothing broad goes into `allowlist-windows.txt`, and the taskbar values YASB touches (`StuckRects3`, `Streams\Desktop`) stay diffed.

## 2026-12-04: Last-resort way out of "needs repair" (approved)
- After three failed retries the banner suggests a restart; then "Keep things as they are" saves the current state (half-finished parts included) as a drift generation, lifts the block and changes nothing on disk. Spec 003 §7 (journal gets `retries` and `resolution`; CLI `resolve --retry | --keep-as-is`), spec 002 F9. Closes the open item below.
- Found while checking the developer PC for M0: virtualization is **disabled in the UEFI firmware** (Lenovo, Ryzen 9 8940HX), so Windows Sandbox can't run until the user enables AMD-V/SVM there, then enables the Sandbox feature (admin + restart).

## 2026-12-04: Spec 003 (engine and state) approved
- `docs/specs/003-engine-and-state.md`: generations as full snapshots, plans derived from the difference, CAS steps with verify, SQLite journal, recovery that rolls back and keeps the user's content on conflict, drift generations, retention 30, M1 CLI limited to a test root and `HKCU\Software\WinRice-Test`.
- Open: a last-resort way out of "needs repair" when retry keeps failing (proposed to the user: suggest a restart, then "keep things as they are", which saves the current state as a manual-changes point and clears the block).

## 2026-12-04: Prototype is the working direction, not final; UI built so its look can change
- The user likes the prototype but isn't sure it is the final look. It stays the working direction; 2–3 alternative directions are explored on the same canvas before M5's UI work starts.
- Rule for M5 (goes into spec 007): the look lives in **design tokens** (CSS custom properties: colours, type, spacing, radii, motion) and a small set of **own UI primitives** (button, card, field, switch, list row, dialog). Screens use only tokens and primitives, never raw colours or one-off styles; logic lives in the backend and stores, not in markup. Then a new colour or type direction is a token change, a new component style is a primitive change, and only a new information architecture (for example sidebar to top tabs) touches screens. The theme-following accent already needs this (the accent is a token).

## 2026-12-04: First clickable prototype (draft, waiting for the user's review)
- Built from spec 002 as a Claude design canvas (private to the user): https://claude.ai/artifact/FHFvJtESXpLrzEAppfhzWW. One interactive screen covers Discover (add-link progress and a specific error), theme page (parts, variant swatches, compatibility and command lines), install plan with the command consent choice and details, applying steps, done with Undo, My setup, History (append-only, pinned "Before WinRice", restore with a plan line) and Settings (language, theme-following accent switch, storage 30, YASB, remove WinRice). A tweak shows the needs-repair banner.
- Look: dark showcase surfaces, Space Grotesk headings over Inter, previews largest; WinRice's own accent is mint (`#7dd3c0`) and the app takes the active theme's accent after an apply (the signature). Theme names are real open palettes; authors and repos are made-up examples.

## 2026-12-04: M0 started: clean skeleton, CI green
- The scaffold is gone (uncommitted Gemini work kept only in a local `git stash`). New skeleton from the official Tauri 2 SvelteKit template (SPA mode): Cargo workspace with `winrice-core` (modules engine, pack, fetch, sys), `winrice-cli` and a thin `src-tauri`; bundle identifier `io.github.raijumounun.winrice`; strict CSP; `core:default` only; NSIS per-user target.
- Controls in place: runes mode forced in `svelte.config.js` (Svelte 4 syntax is a compile error, tested), `svelte-check --fail-on-warnings`, ESLint banning locale-free `toUpperCase`/`toLowerCase`, frontend rules in `src/CLAUDE.md`, workspace lints (`unsafe_code` denied, `unwrap_used` warned), pinned toolchain 1.97.1, `cargo deny`. CI on `windows-latest` with SHA-pinned actions: green on 7e5edf2.
- Sandbox harness in `tools/sandbox/` (snapshot of profile + HKCU, diff against allowlists), self-tested on the host. **Windows Sandbox is not enabled on the developer's PC yet**; the user enables it once (admin + restart).
- Spikes: GitHub archive by SHA answered (`docs/research/2026-12-04-m0-spikes.md`); Mica, YASB MSI, standard-user UAC and the Sandbox baseline wait for Sandbox or the running app; the parser spike moves to the start of M2.

## 2026-12-04: Unrecorded ideas recovered
A scan of the whole conversation (`docs/reviews/2026-12-04-unrecorded-ideas.md`) found five ideas not written down; all are now recorded: monetization (Open 7), game mode for hotkeys (vision, Later), why ADRs matter with AI (ADR README), the pattern names behind ADR 0003 (its Context), and the research rule "record everything" (CLAUDE.md).

## 2026-12-04: Milestone plan approved; pre-production done
- `docs/milestones.md` approved: M0 clean start and spikes, M1 engine, M2 validator, M3 YASB end to end, M4 fetching and links, M5 app (prototype first), M6 distribution and first public preview, M7 YASB gallery import, M8 polish and v1.0; plus the v1 definition of done.
- No scaffold code is reused, not even `write_atomically` (user: it is small enough to rewrite; ADR 0003 and 0009 revised).
- Next phase: M0. The clickable prototype can be done any time before M5.

## 2026-12-04: Developer CLI in v1; MCP server later
- The user proposed an MCP server, partly to make testing easier while developing from a phone over Remote Control. Split in two (approved):
  - **`winrice-cli` in v1** as a development and test tool over the core (ADR 0009): validate, plan, apply, rollback, status, history, doctor, JSON output. Claude Code calls it directly; MCP isn't needed for that. Not shipped in the v1 installer. Real applies during development run in Windows Sandbox, not on the developer's desktop.
  - **MCP server after v1** (vision, Later): read, validate and plan only; applying needs the native dialog on the PC; command consent never through MCP.
- UI checks over Remote Control: the Svelte UI runs in a browser against a fake backend.

## 2026-12-04: Review fixes applied; ADRs 0008–0010 accepted; uninstall asks
- All review findings are applied (`docs/reviews/2026-12-04-review-resolution.md`); ADR 0010 (SQLite state, event-level YAML parser, CSS tokenizer, generated IPC types, `tracing`) added. The user left the fixer's technical defaults to me; accepted as written (subpath syntax `owner/repo//sub`, wallpaper "managed by YASB" mode, non-blocking drift notices, `update_check: false`, systray/notifications widgets allowed, YASB widget user data never removed, ask before switching a user-installed YASB, bundle identifier `io.github.raijumounun.winrice`, vision v0.2 wording).
- **Uninstall (user):** an interactive uninstall asks; the recommended default is "go back to Before WinRice and delete everything", the alternative is "keep my theme and history for a reinstall". A silent uninstall changes nothing because it can't ask. ADR 0008 §6, spec 002 F12.
- ADRs 0008, 0009 and 0010 accepted.

## 2026-12-04: Pre-production review: scope decisions
An independent review of the whole document set (`docs/reviews/2026-12-04-preproduction-review.md`) found 6 critical, 22 important and 15 minor issues. All are to be fixed. Scope decisions on its "cut or postpone" list (user, 2026-12-04; the user is in no hurry and doesn't want v1 cut hard):
- **Accepted:** v1 fetches from GitHub only (identity format stays host-qualified; GitLab/Codeberg later); YASB is installed from its official release MSI verified against a pinned hash, run through `msiexec`, not winget (the user had suggested winget only for ease; one code path is better); one core crate with modules plus the Tauri shell, split later, `pack` kept platform-independent; fuzzing once before the first public release on Linux; the 20% benchmark gate starts after v1 (measure at milestones until then); no "keep the current look" on uninstall in v1.
- **Kept in v1 (rejected cuts):** "install with commands, I accept the risk" stays (the user: without it no real theme can be tested, and problems can't be told apart from missing commands); the variant picker; the theme-following accent (last milestone); winget as a channel for WinRice itself (IntQual is on winget unsigned).
- **Modified:** tool versions: one pinned YASB version per WinRice release; WinRice still switches the installed YASB to it automatically. Per-pack version ranges stay in the format but v1 accepts only ranges that include the pinned version.
- **Process:** until implementation starts, accepted ADRs may be revised in place with a dated revision note; after that, only superseding ADRs.

## 2026-12-03: ADR 0008 and 0009 proposed
- **ADR 0008 (distribution):** NSIS per-user installer; free SignPath Foundation signing (Azure signing is not available in Turkey; Certum is the fallback; unsigned only for previews); Tauri updater on GitHub Releases, checked on open, asks first; winget second channel; uninstall asks "keep the look or go back to Before WinRice" and removes all of WinRice's own residue. Facts: `docs/research/2026-12-03-distribution-facts.md`.
- **ADR 0009 (code structure and testing):** Cargo workspace (core, pack, fetch, sys, thin Tauri shell); Windows access only through traits with failure-injecting fakes; eight test levels including crash-at-every-step and a Windows Sandbox zero-residue diff; Windows CI blocks merges.
- Both wait for the user's approval and an independent review, as 0001–0007 had.

## 2026-12-03: Licence and privacy
- **Licence:** `MIT OR Apache-2.0` (dual, the Rust ecosystem standard and Tauri's own). `LICENSE-MIT`, `LICENSE-APACHE` and a README section added. The `license` fields in `Cargo.toml` / `package.json` are set at the clean start (those files hold uncommitted scaffold changes). Packs keep their own licences (spec 001).
- **Privacy:** no telemetry and no automatic crash reports. Logs stay local in WinRice's state folder (rotated, size-capped, removed by WinRice's uninstaller, ADR 0007). Settings gets a "Copy diagnostic info" button that the user can paste into a GitHub issue; it shows what it contains and leaves out user paths where it can.
- **Known:** the README is the old scaffold's text and overstates the project; it is rewritten at the clean start.

## 2026-12-03: Spec 002 (UX flows) approved; positioning and visual direction
- **Spec 002 approved** (`docs/specs/002-ux-flows.md`): four places (Discover, My setup, History, Settings), flows F1–F10. Default retention: **30 restore points**.
- **Positioning:** "make Windows yours, safely". Not "Windows is bad, we fix it" (alienates the target user, hurts trust in a tool that asks for UAC) and not a plain Windows helper (the user's worry: looking like Windows feels like "more of the same").
- **Visual direction (the user liked the hybrid):** behaves like Windows (chrome, subtle Mica, keyboard, dialogs), looks like WinRice (own accent and heading typeface, dark showcase surfaces, theme previews largest). Proposed signature: the app's accent follows the active theme's palette, with an AA contrast fallback. Details in spec 002 §6.

## 2026-12-03: ADRs 0001–0007 accepted after an independent review
The user approved the ADRs and asked for very high care. An independent review (Opus) found 3 critical, 8 important and 4 minor issues; all were fixed before acceptance. Index: `docs/adr/README.md`. Changes that correct earlier entries:
- **Storage (corrects "Storage" of 2026-12-02):** the store also keeps the after-image of every file WinRice writes (the installed config differs from the pack), and pack folders stay while a retained generation uses them, so any generation can be rebuilt offline. The baseline (state before WinRice first touched a slot) is never pruned. Pruning is by reachability.
- **Guarantee wording:** "never silently half-applied". If recovery can't finish (UAC declined, file locked, MSI busy), WinRice shows a "needs repair" state and blocks new applies until fixed. Inverses are compare-and-swap. The elevated step runs first.
- **Autostart:** HKCU `Run` only; WinRice never creates YASB's admin-only "YASB Reborn" scheduled task. The config is written before YASB's first start so its wizard doesn't run.
- **Frontend:** Svelte 5 chosen (ADR 0002); the earlier note that the user dislikes React was a misreading of the user's WebView question. Visual quality is the first criterion for the UI stack (ADR 0001).
- **New ADR 0007:** backend is the only authority; consent enforced by plan hash; locked-down WebView; strict `winrice://` grammar; WinRice's own residue tracked.
- **Still to verify on Windows Sandbox before the matching features ship:** winget downgrade, YASB MSI uninstall leftovers, archive-by-SHA per host, Mica/Acrylic look in Tauri.

## 2026-12-03: ADRs 0001–0006 drafted (Proposed)
`docs/adr/` (index in its README; facts in `docs/research/2026-12-03-adr-facts.md`): 0001 Tauri 2 shell; 0002 frontend framework, Svelte 5 recommended, **the user's choice is needed**; 0003 typed operations with inverses, write-ahead journal, content-addressed store, append-only generations, MoveFileExW + retry, drift detection; 0004 winget with exact versions, MSI fallback; 0005 host archive downloads per host adapter, no git on the user's PC; 0006 performance targets.
- **Correction to "tool versions switch automatically":** the YASB MSI is per-machine, so every install/upgrade/downgrade needs one UAC prompt. Switching stays automatic (no question from WinRice), but Windows shows the UAC prompt, and the install plan says so up front.

## 2026-12-03: History, storage and variants approved; palette templating is the long-term palette model
- **Approved by the user:** append-only generation history, whole-file content-addressed storage, and variants as file overrides (entry below).
- **Palette templating (planned, after v1 core; the user wants it done the clean, maintainable way).** Goal: one design, many colour palettes, without copying whole `styles.css` files per palette. Model:
  - The author writes one `styles.css.tera` (and optionally `config.yaml.tera`) with named colour slots, for example `{{ palette.base }}`, `{{ palette.accent }}`.
  - Each palette is a small data file (`palettes/mocha.json`) mapping slot names to colours. A variant can then be just "use palette X".
  - WinRice renders the template with the chosen palette at apply time and writes a plain `styles.css`; YASB never sees templates. The rendered output is what the validator checks and what the generation records.
  - A WinRice-defined standard slot vocabulary (base, surface, text, accent, red, green, ...) lets palettes be shared across designs (any design + any Catppuccin/Nord/Gruvbox palette). Authors may add their own slots.
  - The template language is restricted to variable substitution and simple filters (lighten/darken/alpha); no loops, includes or file access, so a template can't do more than produce CSS text.
  - Whole-file variants stay supported, so authors are never forced into templating.

## 2026-12-02: Generation history, variants, install links (proposals awaiting approval unless marked)
- **Append-only history (proposal).** Rolling back never deletes history: going from generation 9 back to 8 creates generation 10 with 8's state, and the next change is 11. Old 9 stays reachable. (Nix model; like `git revert`, not `git reset`.) Old generations are pruned by count/age.
- **Storage (proposal).** Before-images are whole files in a content-addressed store (stored once per unique content). Config files are KBs, so even 1000 generations stay in the tens of MB; no diffs. Pack assets are not snapshotted (re-fetchable from the pinned commit); only files that existed before WinRice touched them are. Manual edits made outside WinRice are captured as a "manual changes" generation the next time WinRice runs (no background watcher). The state format is versioned and migrated on upgrade; during early development an upgrade may warn that old generations can't be restored.
- **Variants (proposal, answers the user's palette question).** A component may declare variants, each a set of file overrides on top of the component's base files (for example `palettes/latte/styles.css` replacing `styles.css`). WinRice shows a variant picker. Authors are not forced: they can also ship separate components or separate packs. Qt CSS has no variables, so a variant overrides whole files in v1; an optional templated palette (one `styles.css` with colour placeholders plus palette files, using the Tera engine) is a later option.
- **Install links (decided by the user: will be added).** `winrice://install/<identity>` opens WinRice with the install plan and consent screen ready. Clicking a web link never installs anything silently; the user confirms with one click. Registering the URI scheme is a tracked registry change.

## 2026-12-02: Spec 001 (theme pack format) approved
`docs/specs/001-theme-pack-format.md`. Answers: manifest is JSON; a pack's identity is its location `<host>/<owner>/<repo>[/<subpath>]` (short form `owner/repo` = github.com; the user's idea, keeps WinRice independent of GitHub; no `id` field in the manifest); repos may hold one pack or a collection of packs in subfolders; official YASB gallery import is in v1 as a milestone after the core apply/rollback, also used as a real-world test set. Next: ADRs (Tauri or not, tool installation, transaction/generation model, performance budget), then UI/UX.

## 2026-12-02: Consent wording explains consequences; single components installable
- **The safe option states its cost.** The consent screen tells a beginner what "install without commands" means: it is the safe way, but features that depend on those commands won't work (ideally naming which widgets are affected).
- **Partial install.** A user can install a single component of a pack (for example only its YASB theme) into their current setup, without the rest of the pack, and without breaking anything else they have. Approved by the user; the user had no objection to the two additions in the entry below (info note on auto version switch, ownership exception).

## 2026-12-02: Approved: command consent, scripts with consent, automatic tool versions, localization
Approves the proposals in the entry below, with these changes from the user:
- **Command consent screen, with progressive disclosure.** A beginner sees one plain sentence and the safe default ("This theme runs 3 commands. Safe option: install without them."); "Show details" expands the per-command list and raw commands for experienced users.
- **Scripts allowed with consent.** If the user accepts the risk, a pack may also ship the script files its commands call, so a theme can be installed complete. Without consent, neither commands nor scripts are installed.
- **Tool versions switch automatically.** When a chosen theme needs another YASB major version, WinRice upgrades or downgrades YASB inside the apply transaction without asking, and shows a short non-blocking note of what it did. Exception (ownership rule): a YASB the user installed before WinRice is not switched silently; WinRice asks once. v1 has only the 2.x adapter, so this matters once 3.x support exists, but the manifest carries the version range from day one.
- **Localization from the start.** Every UI string lives in translation resources from the first line of UI code (cheap now, expensive to retrofit); the backend returns error codes, not display text. Turkish and English at launch; more languages later through the same files.

## 2026-12-02: Proposals awaiting the user's approval (command consent, tool versions)
- **Command consent instead of silent stripping (user's idea, refined).** Silently removing command-capable fields would annoy users. Proposal: before install, WinRice lists every command the pack would run, in plain language and with the raw command (what it starts, when: on click / on a timer / at startup), flags high-risk patterns (downloads, encoded PowerShell, `iwr`/`curl`, script hosts), and offers two clear buttons: "Install without commands" (default) and "Install with commands, I accept the risk". The choice is stored in the apply manifest; if a pack update changes its commands, WinRice asks again. Commands are part of the transaction, so rollback removes them. Open detail for the spec: may a consented pack also ship the script files its commands call?
- **One tool, versioned adapters (YASB 2.x vs 3.x).** YASB stays one tool in WinRice. A pack declares the tool and a version range (for example `yasb >=2.0 <3.0`); WinRice detects the installed YASB version. On a mismatch WinRice explains it in plain words and offers the fix (for example "This theme needs a newer YASB; update it? Your current theme stays as a rollback point; these installed themes will stop working: ..."). The gallery badges or filters themes that don't fit the installed version. Internally each major version gets its own adapter (parse, validate, apply). v1 ships only the 2.x adapter; 3.x packs get "not supported yet".
- **No more competitor analysis** (user, 2026-12-02): the only direct competitor is inactive.

## 2026-12-02: YASB config reference done (input to the pack format spec)
Report: `docs/research/2026-12-02-yasb-config-reference.md` (v2.0.9 source read in full).
- **Two YASB generations.** Stable v2.0.9 (2026-11-27, winget/Scoop/MSI, now LTS) vs the 3.0.0 dev rewrite on `main` (QML layouts/themes, no `widgets:` block, does not read 2.x configs, no stable release yet). **Open decision:** which generation v1 targets, and how the pack format stays ready for 3.x.
- **Command-capable keys (2.x)** are many, not just CustomWidget: `callbacks.*` `exec` (Popen shell=True), `keybindings[].action`, `exec_options.run_cmd`, `wallpapers.run_after`, `applications.app_list[].launch`, `home.menu_list[].command|uri|path`, control center actions, `vscode.cli_command`, `codex_usage.codex_path`, `komorebi.control.config_path`, root `komorebi.*_command` / `glazewm.*_command`, `$env:` expansion and `.env`. The schema types callbacks as plain strings, so the validator must parse them itself.
- **No asset mechanism in YASB;** official themes ship only `config.yaml` + `styles.css`, with no backup and no exec checks. Gallery: 72 themes, 23 use CustomWidget, `exec` callbacks are common, so an appearance-only v1 rejects many existing themes as-is (stripping commands is the practical path).
- **Residue YASB creates:** `HKCU\...\Run\YASB`, Task Scheduler task "YASB Reborn", `%LOCALAPPDATA%\YASB`, user fonts installed by its wizard, and the Windows wallpaper itself.
- Not verified: Qt CSS `url()` remote fetching, animation CPU cost, some widgets classified from schema only.

## 2026-12-02: Vision v0.1 approved; publish-from-app and wallpaper rotation
- **`docs/vision.md` v0.1 approved** by the user.
- **Later feature: publish from the app.** With GitHub sign-in (OAuth device flow, token in Windows Credential Manager), WinRice creates the repo, commits the exported pack and adds the `winrice-theme` topic. Added to the vision's "Later" list.
- **Wallpaper rotation uses YASB, not a WinRice process.** YASB's `WallpapersWidget` has `change_automatically` (seen in the user's config); the interval option name gets confirmed in the pack format spec. Rule: prefer features of the tools or of Windows over a WinRice background process.

## 2026-12-02: Pre-production interview answers (user)
- **Target user:** a Windows user who wants a nicer, more usable desktop but doesn't know how, doesn't know tools like YASB exist, or doesn't want to tinker. They install ready-made themes and switch between them. How they find WinRice (Reddit, YouTube showcases) is marketing, not a design input now.
- **Tools:** YASB first. komorebi is low priority (the user had problems with it). Other tools later.
- **Packs are declarative and safe by construction.** A pack holds tool settings and assets only, never installers, scripts or the tool itself; WinRice installs the tools. Security is enforced by the app (a validator), not by human review or the community. YASB configs can themselves run commands (`exec` callbacks, `yasb.custom.CustomWidget` `run_cmd`, as in the user's own weather widget), so a v1 pack is appearance-only: command-running fields are rejected or stripped with a clear message, and only allowlisted widget types/options pass. Later, maybe: "advanced" packs that show every command and need explicit consent.
- **Discovery:** Obtainium-style: the user pastes a GitHub link; WinRice pins the exact commit it installed. No curated catalog (too much upkeep for one developer). Later, maybe: discovery through a GitHub topic (for example `winrice-theme`), which needs no curation.
- **Zero residue includes the tools WinRice installed.** Ownership is tracked: a tool the user already had before WinRice is never uninstalled by WinRice.
- **No tray, no background process.** WinRice is opened, used and closed. A background component is added only if a feature truly needs one, and then as a small separate process.
- **Future feature: export my setup as a pack.** WinRice scans the user's own YASB setup (config, styles, own widgets, assets), writes the pack folder structure and manifest, and the user only runs `git init` and pushes. Own widgets that run commands are allowed for personal use but get flagged when someone else installs the pack.
- **Approved:** clean start after the ADRs, reusing `write_atomically` and other worthwhile pieces; `.agents/rules/` deleted (done).

## 2026-12-02: Core value is clean, conflict-free theme switching
**Decision (user).** Installing a YASB theme is easy; the product's real value is that applying, switching and removing themes and tools never breaks or conflicts, with zero residue. Motivation: on CachyOS, a friend stacked themes and full "shells" that were not written cleanly, and the system broke. Every design choice is judged against this.

## 2026-12-02: Product vision (from the user, to be refined in pre-production)
A Windows rice manager for users who don't know Linux or programming. It installs ricing tools (YASB, komorebi, whkd, ...), themes them, and removes a theme or a tool with zero residue. Users pick a theme/config for a single tool or a whole theme pack (for example a Catppuccin Mocha pack with a YASB theme, a komorebi config and matching wallpapers). Authors share packs from their own GitHub repos; others install them through the app. If a pack needs a tool the user lacks, the app installs it. whkd gets an easy hotkey-binding UI. Performance matters, both for the app and for the tools it recommends (animations can be costly).

## 2026-12-02: Workflow
Claude Code built-ins: specs in `docs/specs/`, ADRs in `docs/adr/`, plan mode, tests first, `/code-review`. Per feature: brainstorm, spec (user approves), plan, tests, code, review. Opus plans, Sonnet executes. No Superpowers or Spec Kit (radar in ai-playbook, `research/radar/2026-12-02-dev-workflow-tooling.md`). Heavy reading goes to one subagent that writes a file and returns a short summary, to keep the main context small.

## 2026-12-02: Scratch files removed
`test_err.rs`, `src-tauri/test_result.{rs,exe,pdb}` (Rust `?` experiments) and a root-level `titlebar.test.tsx` placeholder (`expect(true)`) were deleted.
