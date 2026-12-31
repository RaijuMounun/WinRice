# WinRice patches to libyaml-safer 0.3.0

Upstream: https://github.com/simonask/libyaml-safer, crates.io 0.3.0, MIT (`LICENSE-MIT`).
Only `src/` (without `src/bin`), the license and the README are copied. Why the crate is vendored: ADR 0010 §2.

## 1. Surrogate-pair escapes (`src/scanner.rs`, double-quoted scalars)

YASB themes write Nerd Font icons as UTF-16 surrogate pairs, `"\uDB81\uDF17"`. The YAML spec reads `\u` as a code point, so upstream refuses both halves; PyYAML (YASB's parser) keeps them. The patch decodes a high-surrogate `\u` escape directly followed by a low-surrogate `\u` escape as one character, and refuses a lone half with the message "found a lone UTF-16 surrogate escape" (WinRice rule L2-012). To be offered upstream as an option; drop this copy once a release has it.

## 2. Three panics on untrusted input (`src/scanner.rs`; found by review of PR 30, 2026-12-31)

Upstream 0.3.0 panics where libyaml's C code doesn't, and WinRice builds with `panic = "abort"`, so a pack's `config.yaml` could end the process. Each case now does what libyaml does:
- `read_line_break` at the end of input does nothing (libyaml's `READ_LINE`), instead of "unexpected end of input"; reached by a block scalar whose last line ends the input (`>#;e\r >`).
- A tag directly followed by `,` in a flow collection goes on, instead of `panic!("TODO: What is expected here?")`; libyaml accepts `[!tag, x]`.
- A lone `\` at the end of a double-quoted scalar is "found unknown escape character" (libyaml reads its NUL sentinel there), instead of an `unwrap()` on `None` (`"\`).

The inputs are in `crates/winrice-core/tests/fixtures/packs/regressions/` and replay on every test run. To be offered upstream (with the user's approval) together with patch 1.
