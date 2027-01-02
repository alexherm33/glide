# Security

## Reporting a problem

Please use **Security > Report a vulnerability** on the GitHub page of this project, and do not open a public issue. Include the version, what an attacker needs, and the steps to reproduce it.

## What Glide protects

Glide runs a small web server on your local network, and treats every request as hostile.

| Threat | Protection |
| --- | --- |
| A stranger on the network connects | A single-use pairing link with a 256-bit random token that expires. Every new device must be approved on the PC, with a code shown on both screens |
| Guessing the short typed code | 20 wrong guesses disable it until there is a new one. Attempts are also limited per device, and approval is still needed |
| One device reads another device's files | Each device has its own session. The server checks every request, and a device sees only what was shared with that device |
| A website you visit contacts Glide | The `Host` and `Origin` headers must match exactly, changes need a CSRF header, and cookies are `HttpOnly` and `SameSite=Strict` |
| A file name escapes the download folder | Names are cleaned, Windows device names are neutralised, and symbolic links and junctions are refused |
| A transfer overwrites a file | The final name is reserved first. Replacing files happens only if you choose that in the settings |
| A device exhausts the PC | Limits on connections, requests, open uploads, text size and waiting time. Free disk space is checked first |
| The phone's page reaches Windows functions | The web server is a separate library without access to the desktop interface. The desktop window loads only its own local files |
| A received file runs by itself | Glide never opens received files on its own |

Sessions end when Glide closes, when you disconnect a device, or after 12 hours without activity. Remembered devices are optional and expire after 90 days; only a hash of their key is stored.

At the start and once a day, Glide asks GitHub over HTTPS for the number of the newest version. GitHub sees your IP address, as any website does, and no other information about you. Glide never downloads or installs anything by itself. You can turn this off under **Settings > General**.

Only if you set up an automatic certificate, Glide also contacts DuckDNS and Let's Encrypt. [docs/TRANSPORT.md](docs/TRANSPORT.md) lists what they learn. The DuckDNS token and the private key are encrypted with your Windows account and never appear in settings, logs or error messages. If the certificate cannot be used, Glide stops accepting connections instead of falling back to HTTP; only you can turn encryption off.

**Photos from an iPhone shortcut.** The secret address that Glide makes for this can add photos and videos, and nothing else: it cannot list, read or change anything. Glide stores only a hash of it, offers it on encrypted connections only, and drops it after 90 days without use, when you remove it under **Settings > Transfers**, or when you forget the device.

Glide listens only on the chosen network adapter. It does not change firewall settings, does not open ports on your router and never asks for administrator rights.

## What Glide does not protect

- **Plain HTTP can be read and changed by someone in control of your network.** That includes the files and the session cookie. Do not use Glide on public or shared Wi-Fi without encryption turned on. See [docs/TRANSPORT.md](docs/TRANSPORT.md).
- Someone who can use your Windows account can read your files, with or without Glide.
- Glide does not scan files for viruses.

## Supported versions

Only the latest release receives fixes.
