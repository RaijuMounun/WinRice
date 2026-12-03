# ADR 0006: Performance budget

Status: Accepted (2026-12-03). Numbers are targets; the first release build is measured against them.
Revised 2026-12-04 after the pre-production review (cut-list item 7 as decided in decisions.md 2026-12-04).

## Context
Performance matters for the app and for the setups it creates (vision). WinRice is closed after use, so its runtime cost while gaming is zero; what users feel is startup, responsiveness and the cost of the YASB setups it installs.

## Options
- No explicit budget, optimise when something feels slow: cheap now, but regressions creep in unnoticed.
- Explicit targets checked by a benchmark (chosen). A per-release blocking gate from the first build is heavy for one developer, so the gate starts after v1.

## Decision
- **Reference machine:** a 4-core / 8-thread CPU from 2020 or later, 8 GB RAM, SSD, Windows 11 (the developer's PC is measured too, and both numbers are recorded).
- **App:** cold start to interactive under 1.5 s; installer under 15 MB; no process left after the window closes.
- **Apply / switch / rollback** of a YASB pack, tool already installed: under 5 s of WinRice's own work, plus the time YASB takes to stop and start and the post-start health check (ADR 0003 §7), measured and shown separately; YASB's stop can take up to about 10 s. Validation of a typical pack under 200 ms.
- **Setups WinRice installs:** the validator caps animation durations and widget/bar counts and warns on short update intervals (spec 001, L6). Recommended defaults favour low CPU (heavy animations off).
- **Measurement:** a scripted benchmark (cold start, working set, apply time). Until v1.0 it runs at each milestone and before the v1.0 release, and misses are recorded in decisions.md. From the first release after v1.0, it runs before each release, and a regression over 20% against the previous release blocks the release until it is fixed or a decision entry explains why it is accepted.

## Consequences
- ADR 0001's memory concern is checked with real numbers from this benchmark.
- Regressions between milestones before v1.0 can go unnoticed for a while; the milestone runs bound how long.
- YASB's own idle CPU/RAM is outside WinRice's control; it may be shown on the pack page later if it can be measured reliably.

## Revisit when
The reference machine no longer matches typical users, or a target is missed twice in a row.
