# Glide

**Your files. Your network.**

Glide moves files between a Windows PC and any phone, tablet or computer on the same network. The other device needs a browser and nothing else: open Glide, scan the code, approve, send.

- No account, no cloud, no advertisements, no tracking.
- No file size limit imposed by Glide. Files go straight to disk, whatever their size.
- Works without an internet connection. Glide goes online only to ask GitHub whether there is a new version, which you can turn off, and for the optional automatic certificate.
- English and Dutch, light and dark.

> **Transfers are not encrypted by default.** Glide uses plain HTTP on your local network, so someone who can intercept traffic there can read what you send. Use it on a network you trust, or turn on encryption with a free automatic certificate under **Settings > Network**. See [Encryption](docs/TRANSPORT.md).

## Use it

1. Start Glide on the PC.
2. Point the phone's camera at the code and open the link.
3. Check that both screens show the same four digits and choose **Allow**.

The phone can now send photos, videos, documents and text. To send the other way, drop files on the Glide window or on a device in the list. They appear on the phone, ready to download.

No camera? Open the address shown under the QR code and type the eight-character code.

Received files are saved in `Downloads\Glide`. You can change this in the settings.

### New iPhone photos with one tap

Apple's Shortcuts app can send the photos and videos of the past week to the PC when you tap an icon on the home screen. Photos that Glide already received this way are skipped. This needs encryption and a shortcut that you build once: the steps are under **Settings > Transfers**.

### If the phone cannot connect

Choose the network name at the top of the window for a connection check. The usual causes:

- The phone uses mobile data or a guest network.
- Windows Firewall blocks Glide. Allow it on **private networks** when Windows asks.
- A VPN is active on one of the devices.

## Install

Glide is made for Windows 11. Windows 10 should work but has not been tested. Download the installer from the releases page; it does not need administrator rights.

**Portable:** unpack the portable ZIP anywhere. The file `glide-portable.txt` next to `Glide.exe` tells Glide to keep its settings in that folder.

The program is not code-signed. Windows SmartScreen or a virus scanner may therefore warn about it or block it. Each release lists SHA-256 checksums so you can check your download.

## Good to know

| Limit | Reason |
| --- | --- |
| A download shows "sent to the browser", never "saved" | Browsers do not report whether a file was stored |
| The phone's screen must stay on while sending | Pages on plain HTTP cannot keep a phone awake, and phones pause pages in the background. An interrupted upload continues where it stopped when the page is back |
| Unfinished uploads are removed when Glide closes | Closing Glide ends every session |
| HEIC thumbnails and JPEG copies need Microsoft's HEIF and HEVC extensions | Glide uses the decoder that Windows uses |
| On Windows 11 the Explorer menu item is under "Show more options" | The short menu is only open to signed app packages |
| Sending a whole folder depends on the phone's browser | Selecting several files always works |

## Build it yourself

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 22 or newer and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for Windows.

```sh
npm ci
npm run dev      # development
npm run build    # installer in target/release/bundle/nsis
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the tests and the project layout, and [SECURITY.md](SECURITY.md) for how Glide protects your PC.

## Licence

[MIT](LICENSE). The licences of the included libraries are in the app under **Settings > About**.
