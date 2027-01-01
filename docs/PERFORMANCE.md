# Performance

Measured on 1 January 2027 with `npm run bench`: release build, Windows 11, NVMe SSD, Avast active, three runs in a row with one file of 0.5 GB. The client ran **on the same computer**. This shows the limits of Glide itself; on a real network, Wi-Fi is normally much slower and decides the speed.

| Measurement | Result |
| --- | --- |
| Start until the QR code is visible | 0.43 to 0.55 s |
| Processor use without transfers | 0.0 % of one core after the first 8 seconds; up to 9.8 % before that in one run |
| Memory of `Glide.exe`, idle | 7 MB |
| Highest memory of `Glide.exe` during transfers, sampled every 2 s | 11 MB |
| Writing 0.5 GB to this drive without Glide | 2267 to 2369 MB/s |
| Phone to computer, one file of 0.5 GB, until it is safely on the disk | 664 to 713 MB/s |
| Computer to phone, the same file | 328 to 342 MB/s |
| Installer / program size | 4.1 MB / 16 MB |

The memory figures leave out the window, which Microsoft WebView2 draws in separate processes.

## One file of 5 GB

| Measurement | Result |
| --- | --- |
| Phone to computer | 813 MB/s, without slowing down: 885 MB/s for the first and 818 MB/s for the last ten pieces |
| Computer to phone | 458 MB/s |
| Highest memory of `Glide.exe` | 16 MB |

This run checked the size of the file, not its contents. The end-to-end test compares contents with a file of 40 MB.

## Not measured yet

- Any transfer over Wi-Fi or to a real phone
- Several devices at the same time

## Lesson

Glide used to close the unfinished file after every 16 MB. The virus scanner then seemed to check the whole file each time, and a transfer became slower the longer it ran: 72 MB/s for 0.5 GB. The file now stays open until it is complete.

Results depend on what else the drive is doing. In an earlier run the same drive managed only 249 MB/s by itself, and Glide received at 268 MB/s.
