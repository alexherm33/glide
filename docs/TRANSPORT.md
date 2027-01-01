# Encryption

## Today

By default Glide uses **plain HTTP**. Nothing is encrypted. Pairing and approval decide *who* may connect, but they do not hide the traffic. The desktop window and the phone's page both say so.

A home Wi-Fi network with a password encrypts the radio signal, but people and devices on the same network may still be able to intercept traffic.

## Encrypted transfers with an automatic certificate

Phones only accept HTTPS for a name that a known authority has checked. Glide can arrange that for you with two free services: [DuckDNS](https://www.duckdns.org) for the name and [Let's Encrypt](https://letsencrypt.org) for the certificate.

1. Sign in to DuckDNS and add a name that you make up.
2. In **Settings > Network**, set **Encryption** to **Automatic certificate**.
3. Enter the name and the token from the DuckDNS page, and choose **Set up encryption**. This takes up to a few minutes.

After that you connect as before, by scanning the code. Files still go directly between the devices.

**What happens**

- Glide points the name at the local address of the PC, now and whenever that address changes.
- It proves to Let's Encrypt with a DNS record that the name is yours (the DNS-01 method of ACME). Nothing on your network has to be reachable from the internet.
- The private key is made on the PC and stays there. The key and the token are stored encrypted by Windows (DPAPI), so only your Windows account can open them.
- Glide renews the certificate in the last third of its life, without interrupting transfers.

**What others learn**

- DuckDNS learns your public IP address, the local address of the PC and when they change. Anyone who knows the name can look up that local address. It is of no use outside your network.
- Let's Encrypt learns your public IP address. The name appears in public certificate logs, as with every certificate, so do not put anything private in it.
- Neither sees your files, device names or anything else. The Let's Encrypt account has no email address.
- Whoever controls the name could request a certificate for it. That includes DuckDNS and anyone who has your token. Keep the token to yourself.

**When it does not work**

- **No internet.** Other devices cannot look up the name. Glide warns below the code and offers **Connect without encryption**. It never switches by itself.
- **Router.** Some routers block names that lead to a local address ("DNS rebind protection"). Glide warns in the same way. Add an exception for `duckdns.org` in the router.
- **Phone with its own DNS or a VPN.** The PC cannot see that. If only the phone cannot connect, turn off "Private DNS" or the VPN to check.
- **Virus scanner.** See below.

## Encrypted transfers with your own certificate

If you have a certificate that your devices **already trust**, Glide can use HTTPS:

1. Get a certificate for a name you control, for example `glide.example.com` through the DNS method of an ACME provider such as Let's Encrypt.
2. Let that name point to the local address of your PC.
3. In **Settings > Network**, set **Encryption** to **My own certificate**, enter the name, and choose the certificate and private key in PEM format.

The window then shows "Encrypted". The address must be the name in the certificate.

If a phone shows a certificate warning, the setup is not right. Do not continue past the warning: it takes away the protection.

Some virus scanners, such as Avast with its web shield, inspect HTTPS traffic on the PC by replacing certificates with their own. Phones then refuse the connection if that also happens to Glide. You may then need an exception for `Glide.exe` in the web shield.

Some routers block names that point to a local address ("DNS rebinding protection"). The router then needs an exception for that name.

## Why is encryption not on by default?

It needs a name, two outside services and internet access on every device. Glide has to work without any of those. These options do not need a name, but fall short:

| Option | Result |
| --- | --- |
| Self-signed certificate | Every phone shows a warning. Teaching people to ignore those is worse than being clear about HTTP |
| Own certificate authority installed on the phone | Works, but that authority could then vouch for any website. Too much risk for a file transfer tool |
| WebRTC DataChannels | Encrypts the data with DTLS, but the page that sets it up still arrives over HTTP. Someone who can change traffic can change that page. It protects against listening, not against tampering |
| Encryption written by Glide in the page | The same weakness, plus home-made cryptography |

## Roadmap

1. **WebRTC as an extra layer** against passive listening, described as exactly that. It needs its own flow control and resume logic.
2. **A companion app** that checks the PC's key from the QR code. This gives full protection without a certificate authority, for people who are willing to install something.
