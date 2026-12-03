# ADR 0005: Fetching packs

Status: Proposed (2026-12-03)

## Context
Packs are identified by location `host/owner/repo[/subpath]` and pinned to a commit (spec 001). Users must not need git installed. GitHub, GitLab and Codeberg/Forgejo must work.

## Options
- **Embedded git (gitoxide/gix or libgit2).** Works with any host, but gix lacks partial clone and sparse checkout, fetch-by-SHA on Windows is unverified, and a full clone downloads the whole history for a small theme.
- **Host archive downloads.** Each host serves a zip/tarball of a given commit. GitLab can also filter by path (but GitLab.com limits archive requests to about 5 per minute); GitHub and Forgejo can't, so WinRice extracts the subpath itself.

## Decision
Archive downloads through a small per-host adapter: resolve the ref to a commit SHA with the host's API, download the archive for that SHA, extract only the pack's subpath into a temp folder, verify file hashes on later re-fetches. Unknown hosts are unsupported until an adapter exists. Downloads are size-capped and extraction rejects symlinks, absolute paths and `..` (zip-slip).

## Consequences
- No git dependency on the user's PC; small downloads.
- GitLab's rate limit needs caching of archives by SHA and a friendly "try again in a minute" message.
- gix can be revisited if a host without archive URLs matters.
