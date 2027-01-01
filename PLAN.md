# Glide: plan

*Your files. Your network.*

Glide moves files between a Windows PC and any device with a browser, over the local network, without accounts, cloud or an app on the phone.

## Architecture

```
core/        glide-core: transfer engine, pairing, network, web server. No Tauri dependency.
src-tauri/   desktop shell: window, tray, dialogs, Explorer menu, IPC commands.
src/         desktop interface (React). Talks to src-tauri through IPC only.
mobile/      browser interface (plain TypeScript). Talks to core through HTTP/WebSocket only.
shared/      i18n helper, formatting and wire types used by both interfaces.
tests/       browser end-to-end tests. Rust integration tests live in core/tests.
```

The phone's web page is served by `glide-core`, which cannot reference Tauri because it is not a dependency. Remote devices therefore have no route to the privileged desktop API.

## Technical decisions

| Topic | Decision | Reason |
| --- | --- | --- |
| Pairing link | 256-bit token in the URL **fragment**, posted by script | Fragments never reach server logs, and link previews cannot use up the single-use token |
| Approval | Both screens show the same 4-digit code; the desktop must approve | The user can see that the request comes from the phone in their hand |
| Session | `HttpOnly; SameSite=Strict` cookie, plus a CSRF header on every change | Native downloads can only authenticate with cookies |
| DNS rebinding | `Host` must equal the exact bound address; `Origin` must match on changes and WebSockets | A hostile website cannot reach the service under its own name |
| Uploads | Chunked `PUT` at an explicit offset | Resumes at the exact byte that reached the disk |
| Disk writes | Bounded channel to one blocking writer, which also hashes | Backpressure and fixed memory use per transfer |
| Finalising | Reserve the name with `create_new`, then rename over it | Atomic, and never overwrites an existing file |
| Integrity | SHA-256 in Rust (`sha2`) and in a worker on the phone (`@noble/hashes`) | WebCrypto is not available on plain HTTP pages |
| Downloads | Native browser download with `Range` support | Blobs would load large files into phone memory |
| Download status | "Sent", never "saved" | Browsers do not report whether a file was stored |
| ZIP | Streamed, stored without compression, ZIP64 | Constant memory; photos and videos do not compress |
| HEIC | Windows Imaging Component | The pure Rust decoder is AGPL; libheif needs a C++ toolchain |
| Settings and history | JSON files written atomically | A few hundred records do not justify SQLite |
| Network changes | `if-watch` (OS notifications) | No polling |

## Transport security

Plain HTTP on a local network is **not encrypted**. Options investigated:

1. **Self-signed HTTPS.** Rejected: it requires people to click through a browser warning.
2. **WebRTC DataChannels (DTLS).** Encrypts the data, but the page's JavaScript still arrives over HTTP. Someone who can alter traffic can alter that script. It stops passive listening only, and would have to be described that way.
3. **HTTPS with a certificate the phone already trusts.** Real protection. Built in two optional forms: the user's own certificate, and an automatic one from Let's Encrypt for a free DuckDNS name (`core/src/certificate`).

Decision: HTTP by default with a clear notice, and option 3 as an optional setting. Option 2 stays on the roadmap in `docs/TRANSPORT.md`.

## Phases and acceptance criteria

- [x] **1. Working MVP**: scan, approve, send and receive in both directions with measured progress.
- [x] **2. Reliability**: queue, several devices, files over 4 GB, cancel, retry, resume, SHA-256 and diagnostics.
- [ ] **3. Design and usability**: both interfaces, themes, settings, English and Dutch are done. *Open: a check with Narrator and with only the keyboard.*
- [ ] **4. Advanced**: text, previews, folders, history and optional HTTPS are done. *Open: tray, Explorer menu, notifications and start with Windows are built but need a check by hand.*
- [ ] **5. Release**: security review, tests, benchmark, installer, portable build, CI and documentation are written. *Open: GitHub Actions has never run, the installer has not been tried on a clean PC, and most of `docs/MANUAL_TESTS.md` still has to be done. A first try with a real phone worked on 1 January 2027.*

A phase is done when it builds, its tests pass and lint is clean. Checks that need a physical phone are listed in `docs/MANUAL_TESTS.md` and are not counted as passed.

## Brand

- Name: **Glide**. Repository: `glide`. Identifier: `app.glide.desktop`. Default folder: `Downloads/Glide`.
- Tagline: "Your files. Your network."
- Logo: a folded paper airplane (`mobile/public/icon.svg`).
- Brand colour `#528BFF`, used for the logo and the dark theme. Buttons in the light theme use `#2563EB`, because white text on `#528BFF` has a contrast of only 3.3:1.
- The project was briefly called "Drop". Use "drop" only as a technical term: drag and drop, `onDrop`, Rust's `Drop` trait.
