# Manual tests

These need real devices. **None of them is covered by the automated tests**, and a box is ticked only after someone has done it. The automated tests use Chrome and the WebKit engine on a PC, which is close to a phone but not the same.

Write down the Glide version, device, operating system version and browser.

## Every device

Repeat for iPhone Safari, Android Chrome, Android Firefox, and Edge and Firefox on another computer.

- [ ] Scan the code with the camera app, compare the digits and approve
- [ ] Deny a request: the device is told
- [ ] Type the address and the code by hand
- [ ] Send 20 photos at once
- [ ] Take a photo from the page and send it
- [ ] Send a document from the file picker
- [ ] Download one file, and several files as a ZIP; both open correctly
- [ ] Send text and a link in both directions, and copy it
- [ ] Turn the screen off while sending, and on again: the upload continues
- [ ] Refresh the page while connected
- [ ] Turn the device: nothing is cut off, also around the notch
- [ ] Use the page in light and dark mode
- [ ] Disconnect from the PC: the page says so at once

## Files

- [ ] A video over 4 GB from an iPhone; compare the size and play it
- [ ] A video over 4 GB to an Android phone
- [ ] iPhone HEIC photos: thumbnail, correct rotation, original kept, JPEG copy when turned on
- [ ] A folder from Android Chrome and from a computer
- [ ] Names with accents, emoji and Chinese characters

## Network

- [ ] PC on Ethernet, phone on Wi-Fi
- [ ] Both on Wi-Fi
- [ ] Router without an internet connection
- [ ] Automatic certificate: set up with a real DuckDNS name, then connect with an iPhone and an Android phone without a warning
- [ ] iPhone shortcut: new photos arrive, a second run reports them as already there, and HEIC, videos and the notification are right
- [ ] Automatic certificate without internet: the warning appears and connecting without encryption works
- [ ] Automatic certificate with a virus scanner that inspects HTTPS
- [ ] Windows mobile hotspot
- [ ] Guest Wi-Fi: the connection check gives useful advice
- [ ] VPN active on the PC
- [ ] Unplug the cable while sending, and plug it in again
- [ ] Switch the PC to another network: a new code appears

## Windows

- [ ] Install on a clean Windows 11 PC, and answer the firewall question
- [ ] Drag files from Explorer onto the window and onto a device
- [ ] Paste files and an image
- [ ] Explorer menu: one file, several files, a folder
- [ ] Tray: close, open again, quit
- [ ] Start with Windows
- [ ] Notifications and sounds
- [ ] The PC does not sleep during a long transfer
- [ ] Two screens with different scaling; the window position is remembered
- [ ] Use everything with only the keyboard, and with Narrator
- [ ] Uninstall: received files stay, the Explorer menu item is gone
