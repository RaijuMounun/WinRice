"""CSSProcessor harness (spec 004 §5.7.1 guard 1, guarantee 3 of §7.3).

Runs YASB 2.0.9's own `CSSProcessor` (vendored, `vendor/css_processor.py`)
on the cases `cases_for_the_css_harness` writes with `WINRICE_CSS_OUT` set:

- `input__…`: a pack's `styles.css`. YASB's preprocessing up to the `var()`
  substitution (comments, imports, `:root`, `var()`, but not the
  `#RRGGBBAA`, `-qproperty-` and `url()` rewrites, which WinRice leaves to
  YASB) must give exactly `processed.txt`, WinRice's reading of the file.
  Every range in `removed.json` (an L5-013 removal) must still hold a
  `var(` there, so no declaration YASB resolved is removed.
- `output__…`: WinRice's rendered output. YASB's full `process()` must only
  drop the `yasb_colors.css` import and do the two rewrites.

Exits 1 and lists every difference when a case fails, 2 when the folder
holds no cases or lacks a kind.
"""

import difflib
import ntpath
import os
import sys
import types
from pathlib import Path

# No bytecode next to the vendored file (PR 25 review finding 1).
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent / "vendor"))
import css_processor  # noqa: E402

# YASB runs on Windows, where `C:/WinRice/…` (a rendered folder) is
# absolute; elsewhere only that one check needs Windows' rule.
css_processor.os = types.SimpleNamespace(
    path=types.SimpleNamespace(
        dirname=os.path.dirname,
        join=os.path.join,
        normpath=os.path.normpath,
        isfile=os.path.isfile,
        isabs=ntpath.isabs,
    )
)

IMPORT = '@import "yasb_colors.css";'


def preprocessed(path):
    """YASB's text before its three rewrites, as `process()` builds it."""
    p = css_processor.CSSProcessor(str(path))
    p._css_to_qt_hex_alpha = lambda css: css
    css = p._remove_comments(p.css_content)
    css = p._process_imports(css)
    css = p._remove_comments(css)
    css = p._extract_and_replace_variables(css)
    # WinRice reads past a BOM (spec 004 §5.7); its output has none.
    return css.removeprefix("\ufeff")


def diff(want, got):
    lines = difflib.unified_diff(
        want.splitlines(keepends=True), got.splitlines(keepends=True), "WinRice", "YASB", n=1
    )
    return [l.rstrip("\n") for l in lines][:40]


def input_case(case):
    import json

    want = (case / "processed.txt").read_bytes().decode("utf-8")
    got = preprocessed(case / "styles.css")
    problems = diff(want, got) if got != want else []
    raw = want.encode("utf-8")
    for start, end in json.loads((case / "removed.json").read_text()):
        decl = raw[start:end].decode("utf-8")
        if "var(" not in decl.lower():
            problems.append(f"removed {decl!r} holds no var(")
    return problems


def output_case(case):
    text = (case / "styles.css").read_bytes().decode("utf-8")
    p = css_processor.CSSProcessor(str(case / "styles.css"))
    # The import leaves what the colours file holds besides its comments
    # and its `:root` block: the blank lines they were on.
    colors = css_processor.CSSProcessor(str(case / "yasb_colors.css"))
    left = colors._extract_and_replace_variables(colors._remove_comments(colors.css_content))
    assert not left.strip(), left
    want = p._normalize_qproperty(p._css_to_qt_hex_alpha(text.replace(IMPORT, left, 1)))
    got = p.process()
    return diff(want, got) if got != want else []


def self_test():
    """The comparison sees a change YASB would make."""
    assert diff("a { b: c; }\n", "a { b: d; }\n")
    assert not diff("x\n", "x\n")


def main(folder):
    self_test()
    cases = sorted(p for p in Path(folder).iterdir() if p.is_dir())
    kinds = {c.name.split("__")[0] for c in cases}
    if kinds != {"input", "output"}:
        print(f"case kinds {sorted(kinds)}, expected input and output")
        return 2
    failed = 0
    for case in cases:
        run = input_case if case.name.startswith("input__") else output_case
        problems = run(case)
        if problems:
            failed += 1
            print(f"{case.name}:")
            for line in problems:
                print(f"  {line}")
    print(f"{len(cases)} cases, {failed} differ")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
