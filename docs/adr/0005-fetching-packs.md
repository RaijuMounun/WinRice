# ADR 0005: Fetching packs

Status: Accepted (2026-12-03)

## Context
Packs are identified by location `host/owner/repo[/subpath]` and pinned to a commit (spec 001). Users must not need git installed. GitHub, GitLab and Codeberg/Forgejo must work; spec 001's "not only GitHub" means any host that has an adapter.

## Options
- **Embedded git (gitoxide/gix or libgit2).** Works with any git host, but gix lacks partial clone and sparse checkout, fetch-by-SHA on Windows is unverified, and a full clone downloads the whole history for a small theme.
- **Host archive downloads.** Each host serves a zip/tarball of a given commit. GitLab can also filter by path (GitLab.com limits archive requests to about 5 per minute); GitHub and Forgejo can't, so WinRice extracts the subpath itself.

## Decision
1. **Per-host adapters** (GitHub, GitLab, Forgejo/Codeberg in v1): resolve the ref to a commit SHA with the host's API, download the archive for that SHA, extract only the pack's subpath into a temp folder. Unknown hosts get a clear "not supported yet". Archive download by SHA is to be verified per host when the adapter is built; if a host can't, its adapter uses gix for that host only.
2. **Fork commits.** On GitHub a commit from a fork can be served under the original repo's URL. The adapter checks that the pinned commit is reachable from a branch or tag of the named repo, so a pack can't be impersonated by a fork's commit.
3. **Extraction safety:** caps on download size, uncompressed size and file count; reject symlinks, absolute paths, `..`, NTFS alternate data streams (`:`), reserved device names (`CON`, `NUL`, ...), case-only name collisions and over-long paths.
4. **Rate limits.** GitHub allows 60 unauthenticated API requests per hour per IP; GitLab.com about 5 archive requests per minute. Archives are cached by SHA, API calls are kept to one per install/update check, and limits produce a friendly "try again later" message. Signing in with GitHub (planned for publishing) also raises the limit.

## Consequences
- No git dependency on the user's PC; small downloads.
- Each host adapter needs tests with recorded responses, including the fork check and every rejected archive entry kind.

## Revisit when
A host without archive downloads matters, or gix gains sparse fetch by SHA on Windows.
