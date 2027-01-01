# Encryption

## Today

By default Glide uses **plain HTTP**. Nothing is encrypted. Pairing and approval decide *who* may connect, but they do not hide the traffic. The desktop window and the phone's page both say so.

A home Wi-Fi network with a password encrypts the radio signal, but people and devices on the same network may still be able to intercept traffic.

## Encrypted transfers with your own certificate

If you have a certificate that your devices **already trust**, Glide can use HTTPS:

1. Get a certificate for a name you control, for example `glide.example.com` through the DNS method of an ACME provider such as Let's Encrypt.
2. Let that name point to the local address of your PC.
3. In **Settings > Network**, turn on **Encrypt with my own certificate**, enter the name, and choose the certificate and private key in PEM format.

The window then shows "Encrypted". The address must be the name in the certificate.

If a phone shows a certificate warning, the setup is not right. Do not continue past the warning: it takes away the protection.

Some virus scanners, such as Avast with its web shield, inspect HTTPS traffic on the PC by replacing certificates with their own. Phones then refuse the connection if that also happens to Glide. You may then need an exception for `Glide.exe` in the web shield.

Some routers block names that point to a local address ("DNS rebinding protection"). The router then needs an exception for that name.

## Why not encrypt everything automatically?

| Option | Result |
| --- | --- |
| Self-signed certificate | Every phone shows a warning. Teaching people to ignore those is worse than being clear about HTTP |
| Own certificate authority installed on the phone | Works, but that authority could then vouch for any website. Too much risk for a file transfer tool |
| WebRTC DataChannels | Encrypts the data with DTLS, but the page that sets it up still arrives over HTTP. Someone who can change traffic can change that page. It protects against listening, not against tampering |
| Encryption written by Glide in the page | The same weakness, plus home-made cryptography |

## Roadmap

1. **WebRTC as an extra layer** against passive listening, described as exactly that. It needs its own flow control and resume logic.
2. **A certificate per installation** through a public name service, in the way some home servers do it. This gives real HTTPS without warnings, but needs a domain, a service to run and an internet connection for renewal. That conflicts with working entirely offline, so it would stay optional.
3. **A companion app** that checks the PC's key from the QR code. This gives full protection without a certificate authority, for people who are willing to install something.
