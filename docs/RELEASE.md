# Release checklist

1. Set the repository address in `src-tauri/Cargo.toml` (`repository`). The About tab shows the project page and the update check only when it is filled in.
2. Raise the version in `Cargo.toml`, `package.json` and `src-tauri/tauri.conf.json`.
3. Run everything: `npm run lint`, `npm run typecheck`, `npm test`, `cargo fmt --all --check`, `cargo clippy --workspace --all-targets`, `cargo test -p glide-core`.
4. Build with `npm run build`, then run `npm run test:e2e` and `npm run bench`. Update the figures in `docs/PERFORMANCE.md`.
5. Check dependencies: `npm audit --omit=dev` and `cargo audit`.
6. Go through `docs/MANUAL_TESTS.md` on at least one iPhone and one Android phone.
7. Push a tag such as `v0.1.0`. GitHub Actions builds the installer, the portable ZIP and the checksums, and puts them in a **draft** release.
8. Install the draft on a clean PC, write the release notes and publish.

Code signing is not set up. Without it, SmartScreen and some virus scanners warn about the download.
