"""PyYAML harness (spec 004 §10.4, guarantee 3 of §7.3).

For every `<name>.yaml` in the folder given, loads it the way YASB 2.0.9
loads its config (`open(path, encoding="utf-8")`, then `yaml.safe_load`,
src/core/config.py) and compares the result with `<name>.json`, WinRice's
reading of the same text. Types are compared strictly: Python's `True == 1`
and `1 == 1.0` must not hide a bool, int or float WinRice read differently.

The pairs are written by the `pairs_for_the_pyyaml_harness` test with
`WINRICE_PYYAML_OUT` set. Exits 1 and lists every difference when any pair
differs, 2 when the folder holds no pairs.
"""

import json
import math
import sys
from pathlib import Path

import yaml

WANT_VERSION = "6.0.3"


def differences(a, b, at="$"):
    """Where `a` (PyYAML) and `b` (WinRice) differ, as readable lines."""
    if type(a) is not type(b):
        return [f"{at}: PyYAML {type(a).__name__} {a!r}, WinRice {type(b).__name__} {b!r}"]
    if isinstance(a, dict):
        out = []
        for k in sorted(set(a) | set(b), key=repr):
            if k not in a or k not in b:
                out.append(f"{at}: key {k!r} only in {'WinRice' if k in b else 'PyYAML'}")
            else:
                out.extend(differences(a[k], b[k], f"{at}.{k}"))
        return out
    if isinstance(a, list):
        if len(a) != len(b):
            return [f"{at}: PyYAML {len(a)} items, WinRice {len(b)}"]
        out = []
        for i, (x, y) in enumerate(zip(a, b)):
            out.extend(differences(x, y, f"{at}[{i}]"))
        return out
    if isinstance(a, float):
        # `-0.0 == 0.0` in Python; the sign is part of the value.
        same = (math.isnan(a) and math.isnan(b)) or (a == b and math.copysign(1, a) == math.copysign(1, b))
        return [] if same else [f"{at}: PyYAML {a!r}, WinRice {b!r}"]
    return [] if a == b else [f"{at}: PyYAML {a!r}, WinRice {b!r}"]


def joined(value):
    """PyYAML keeps a `\\udXXX\\udXXX` escape pair as two surrogate code
    points; YASB hands strings to Qt, whose UTF-16 joins them into one
    character, which is how WinRice reads (and writes) them."""
    if isinstance(value, str):
        return value.encode("utf-16", "surrogatepass").decode("utf-16")
    if isinstance(value, list):
        return [joined(v) for v in value]
    if isinstance(value, dict):
        return {joined(k): joined(v) for k, v in value.items()}
    return value


def self_test():
    """The comparison sees the differences Python's `==` hides."""
    assert differences(True, 1) and differences(1, 1.0) and differences(0, False)
    assert differences({1: "a"}, {"1": "a"}) and differences(["a"], ["a", "b"])
    assert not differences({"a": [1, 2.5, None, "x"]}, {"a": [1, 2.5, None, "x"]})
    assert differences(-0.0, 0.0) and not differences(-0.0, -0.0)
    assert joined({"\udb81\udf17": ["\udb81\udf17"]}) == {"\U000f0717": ["\U000f0717"]}


def main(folder):
    self_test()
    if yaml.__version__ != WANT_VERSION:
        print(f"PyYAML {yaml.__version__}, the harness pins {WANT_VERSION}")
        return 1
    pairs = sorted(Path(folder).glob("*.yaml"))
    kinds = {p.name.split("__")[0] for p in pairs}
    if kinds != {"in", "out", "rendered"}:
        print(f"pair kinds {sorted(kinds)}, expected in, out and rendered")
        return 2
    if not pairs:
        print(f"no pairs in {folder}")
        return 2
    failed = 0
    for path in pairs:
        with open(path, encoding="utf-8") as stream:
            loaded = yaml.safe_load(stream)
        with open(path.with_suffix(".json"), encoding="utf-8") as f:
            winrice = json.load(f)
        # Only a pack's own text may hold an escaped surrogate pair; an
        # output must write the character itself (PR 24 review finding 3).
        if path.name.startswith("in__"):
            loaded = joined(loaded)
        diff = differences(loaded, winrice)
        if diff:
            failed += 1
            print(f"{path.name}:")
            for line in diff:
                print(f"  {line}")
    print(f"{len(pairs)} pairs, {failed} differ")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1]))
