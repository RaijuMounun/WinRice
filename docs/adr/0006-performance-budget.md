# ADR 0006: Performance budget

Status: Proposed (2026-12-03). Numbers are targets; the first release build is measured against them.

## Context
Performance matters for the app and for the setups it creates (vision). WinRice is closed after use, so its runtime cost while gaming is zero; what users feel is startup, responsiveness and the cost of the YASB setups it installs.

## Decision
- **App:** cold start to interactive under 1.5 s on a mid-range PC; installer under 15 MB; no background process after the window closes.
- **Apply / switch / rollback** of a YASB pack (tool already installed): under 5 s end to end including the YASB restart; validation of a typical pack under 200 ms.
- **Setups WinRice installs:** the validator caps animation durations and widget/bar counts and warns on short update intervals (spec 001, L6). Recommended defaults favour low CPU (heavy animations off).
- **Measurement:** a scripted benchmark (cold start, working set, apply time) runs before each release; a regression over 20% blocks the release.

## Consequences
- ADR 0001's memory concern is checked with real numbers from this benchmark.
- YASB's own idle CPU/RAM is outside WinRice's control but is shown on the pack page later if it can be measured reliably.
