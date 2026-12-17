# WinRice patches to libyaml-safer 0.3.0

Upstream: https://github.com/simonask/libyaml-safer, crates.io 0.3.0, MIT (`LICENSE-MIT`).
Only `src/` (without `src/bin`), the license and the README are copied. Why the crate is vendored: ADR 0010 §2.

## 1. Surrogate-pair escapes (`src/scanner.rs`, double-quoted scalars)

YASB themes write Nerd Font icons as UTF-16 surrogate pairs, `"\uDB81\uDF17"`. The YAML spec reads `\u` as a code point, so upstream refuses both halves; PyYAML (YASB's parser) keeps them. The patch decodes a high-surrogate `\u` escape directly followed by a low-surrogate `\u` escape as one character, and refuses a lone half with the message "found a lone UTF-16 surrogate escape" (WinRice rule L2-012). To be offered upstream as an option; drop this copy once a release has it.
