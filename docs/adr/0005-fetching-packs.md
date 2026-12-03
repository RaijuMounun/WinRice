# ADR 0005: Fetching packs

Status: Accepted (2026-12-03)
Revised 2026-12-04 after the pre-production review (findings I15, I17, M2; cut-list item 1 as decided in decisions.md 2026-12-04).

## Context
Packs are identified by location `host/owner/repo[//subpath]` and pinned to a commit (spec 001 §4.1). Users must not need git installed. The identity is host-qualified so that other hosts can be added later without changing it. v1 fetches from GitHub only (decided 2026-12-04); GitLab and Codeberg/Forgejo come later.

## Options
- **Embedded git (gitoxide/gix or libgit2).** Works with any git host, but gix lacks partial clone and sparse checkout, fetch-by-SHA on Windows is unverified, and a full clone downloads the whole history for a small theme.
- **Host archive downloads.** Each host serves a zip/tarball of a given commit. GitLab can also filter by path (GitLab.com limits archive requests to about 5 per minute); GitHub and Forgejo can't, so WinRice extracts the subpath itself.

## Decision
1. **Per-host adapters.** v1 has one: GitHub. It resolves the ref to a commit SHA with the API, downloads the archive for that SHA, and extracts only the pack's subpath into a temp folder. Any other host gets "Only GitHub links work in this version". Archive download by SHA is verified when the adapter is built. GitLab and Forgejo/Codeberg adapters follow the same interface later; if a host can't serve an archive by SHA, its adapter uses gix for that host only.
2. **Canonical identity.** Owner and repo are stored in the case the GitHub API returns (GitHub names are case-insensitive), so one pack never appears twice. The adapter also stores GitHub's immutable `repository.id` at install. If a later fetch of the same identity returns a different id (the account was renamed and someone else took the old name), WinRice warns and does not offer the update as the same pack.
3. **Fork commits.** On GitHub a commit from a fork can be served under the original repo's URL. When the commit came from the user or a link (`@<commit>`), the adapter checks that it is reachable from a branch or tag of the named repo, so a pack can't be impersonated by a fork's commit. A commit resolved from the default branch is reachable by construction and needs no check.
4. **Extraction safety:** caps on download size, uncompressed size and file count; reject symlinks, absolute paths, `..`, NTFS alternate data streams (`:`), reserved device names (`CON`, `NUL`, ...), case-only name collisions and over-long paths.
5. **Rate limits and update checks.** GitHub allows 60 unauthenticated API requests per hour per IP. Archives are cached by SHA, an install or update check uses at most two API calls (resolve, plus the fork check when needed), and limits produce a friendly "try again later" message. Pack updates are checked only when the user opens My setup, at most once per pack per day (spec 002 F11). Signing in with GitHub (planned for publishing) also raises the limit.

## Consequences
- No git dependency on the user's PC; small downloads.
- The GitHub adapter needs tests with recorded responses, including the fork check, the repository-id check and every rejected archive entry kind.
- Users with packs on other hosts wait for a later version; their links are refused with a clear message, not misread.

## Revisit when
Adding the GitLab or Codeberg adapter, a host without archive downloads matters, or gix gains sparse fetch by SHA on Windows.
