# Contributing

Bug reports and pull requests are welcome. For a larger change, please open an issue first.

## Layout

| Folder | Contents |
| --- | --- |
| `core/` | The engine: pairing, transfers, network and web server. Knows nothing about the desktop app |
| `src-tauri/` | The Windows program around it |
| `src/` | The desktop interface (React) |
| `mobile/` | The page that phones open (plain TypeScript) |
| `shared/` | Code that both interfaces use |
| `tests/` | End-to-end test and benchmark |

[PLAN.md](PLAN.md) explains the decisions behind this.

## Checks

```sh
npm run lint && npm run typecheck && npm test
npm run build:frontend          # the Rust code embeds these pages
cargo fmt --all --check
cargo clippy --workspace --all-targets
cargo test -p glide-core
```

End to end, with the real program and a simulated phone:

```sh
npx tauri build --debug --no-bundle
npm run test:e2e                # or: node tests/e2e/run.mjs webkit
```

For the WebKit version, run `npx playwright install webkit` once.

Network tests run four at a time (`.cargo/config.toml`). With more, some virus scanners that filter network traffic stall.

## Rules

- Text that people see goes in `src/locales` or `mobile/src/locales`, in both English and Dutch. A test checks that they match.
- Nothing may load from the internet while Glide runs, except the version check in `src-tauri/src/updates.rs` and the optional certificate in `core/src/certificate`.
- The certificate tests need [Pebble](https://github.com/letsencrypt/pebble/releases): put `pebble.exe` and `pebble-challtestsrv.exe` in one folder and set `PEBBLE_DIR` to it. Without it they are skipped.
- New routes need a test for a request without a session and for a request from another device.
- No telemetry, accounts or advertisements.
- "Drop" is only used as a technical term, such as drag and drop.
