# WinRice

Make Windows yours, safely.

WinRice installs and themes Windows ricing tools (YASB first) from theme packs shared as git repositories. Applying, switching and removing a theme never breaks your setup and leaves nothing behind: every change is recorded, and you can go back to any earlier point, including how your PC was before WinRice.

**Status:** early development. Nothing is ready to install yet. The design is written down first:

- [Technical overview: done and to do](docs/technical-overview.md)
- [Vision and v1 scope](docs/vision.md)
- [Milestone plan](docs/milestones.md)
- [Theme pack format](docs/specs/001-theme-pack-format.md) and [UX flows](docs/specs/002-ux-flows.md)
- [Architecture decision records](docs/adr/README.md)
- [Decision log](docs/decisions.md)

## Building

Requirements: Windows 11, Rust (the version in `rust-toolchain.toml` is installed automatically by rustup), Node.js 24, and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```powershell
npm ci
npm run tauri dev
```

Checks that CI runs:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm run lint
npm run check
```

The developer CLI (not shipped to users): `cargo run -p winrice-cli -- --version`.

## License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT license](LICENSE-MIT) at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in WinRice by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
