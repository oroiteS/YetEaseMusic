<div align="center">

<img src="doc/logo.svg" width="96" alt="YetEase Music">

# YetEase Music

**A fast, clean and good-looking third-party client for NetEase Cloud Music**

Rust native core × Flutter-rendered UI · Cross-platform for Linux, Windows, macOS, Android and the terminal

[中文](README.md) · [Architecture](doc/architecture.md) · [Build from source](doc/building.md)

![Linux](https://img.shields.io/badge/Linux-available-2ea44f?logo=linux&logoColor=white)
![Windows](https://img.shields.io/badge/Windows-available-2ea44f?logo=windows&logoColor=white)
![macOS](https://img.shields.io/badge/macOS-available-2ea44f?logo=apple&logoColor=white)
![Android](https://img.shields.io/badge/Android-available-2ea44f?logo=android&logoColor=white)
![CLI](https://img.shields.io/badge/CLI-available-2ea44f?logo=gnometerminal&logoColor=white)
![License](https://img.shields.io/badge/license-MIT-blue)

<img src="doc/screenshots/now-playing.webp" alt="Now playing: cover-tinted backdrop, spinning vinyl and bilingual synced lyrics">

</div>

---

## Why

NetEase has never really cared about these places:

- **Linux** – the official native client stopped at 1.2.1 in 2019 and can no longer stream;
- **Windows tablets** – only a mouse-first desktop app, awkward to use by touch;
- **Android** – the official app is bloated with ads and social feeds;
- **The terminal** – nothing at all.

YetEase fills those gaps: **one core, many front-ends, each feeling native to where it runs.**

## Highlights

### ⚡ Native speed

Decoding, caching, networking and lyric parsing all run in **Rust**. On its own, the playback core stays at about **16 MB** of resident memory. Songs play while they download and become an offline cache once finished, so replays cost no bandwidth.

### 🎨 A native look and feel

The UI is drawn by **Flutter**, following the layout and details of the official Windows and iPad apps:

- the now-playing screen derives its gradient from the album art, the record spins while playing and the tonearm lifts on pause;
- lyrics scroll line by line with translations, and clicking a line seeks to it;
- light / dark themes and adjustable UI scaling, crisp on HiDPI screens.

### 🧩 One core, every platform

Protocol, playback, queue and cache live in a shared Rust core; the UI layer only decides how things look. That means:

- the desktop app and the CLI share the **same** playback engine;
- porting to a new platform means building a UI, not rewriting the logic;
- narrow windows switch to a compact layout, ready for mobile screens.

### 🔒 Clean

- **Talks to NetEase's official API directly** – no third-party servers in between;
- **No ads**, no promotions, no telemetry;
- your login stays on your own machine.

## Screenshots

<table>
  <tr>
    <td width="50%"><img src="doc/screenshots/home.webp" alt="Discover"></td>
    <td width="50%"><img src="doc/screenshots/flathub/playlist-dark.png" alt="Playlist (dark)"></td>
  </tr>
  <tr>
    <td align="center">Recommended playlists</td>
    <td align="center">Playlist · dark mode</td>
  </tr>
  <tr>
    <td width="50%"><img src="doc/screenshots/search.webp" alt="Search"></td>
    <td width="50%"><img src="doc/screenshots/settings.webp" alt="Settings"></td>
  </tr>
  <tr>
    <td align="center">Search</td>
    <td align="center">Settings: quality, overseas mode, theme and scaling</td>
  </tr>
</table>

<p align="center">
  <img src="doc/screenshots/compact.webp" width="300" alt="Compact layout"><br>
  <sub>Compact layout for narrow windows</sub>
</p>

## Features

| | Status |
|---|---|
| QR-code login; playlists, likes, daily picks and play history synced with your phone | ✅ |
| Discover / playlist square / charts, podcasts, followed users | ✅ |
| Playlist, album and artist pages; click any artist or album name to jump there | ✅ |
| Search songs / playlists / albums / artists with infinite scrolling | ✅ |
| Like, heartbeat mode, create playlists, add songs to playlists | ✅ |
| One saved queue with play-next and clear actions. Restarting restores the selection and order | ✅ |
| Sequential, repeat all, repeat one, balanced shuffle (less-played tracks first), and random shuffle | ✅ |
| Daily picks saved for the local calendar day. Heartbeat draws on frequent plays on this device, your own playlists and likes, keeping the queue hidden | ✅ |
| Stream-while-downloading with a size-capped cache, Standard to Hi-Res quality | ✅ |
| Word-by-word (karaoke) lyrics, translations, click to seek, similar songs | ✅ |
| Desktop lyrics (transparent overlay, word-by-word fill, lockable) | ✅ |
| Song comments (hot + latest) | ✅ |
| Downloads with embedded tags and cover art, local music library | ✅ |
| System media controls: Linux MPRIS (media keys, GNOME panel), Windows SMTC, macOS Now Playing | ✅ |
| System tray; keeps playing after you close the window | ✅ |
| Light / dark theme, UI scaling, overseas mode | ✅ |
| Log export (credentials redacted) for bug reports | ✅ |
| In-app update check, changelog and one-click update (keeps your install method and location) | ✅ |
| CLI and terminal UI (`yetease tui`) | ✅ |
| Save albums, follow artists, save playlists¹ | ✅ |
| Android background playback, notification / lock-screen controls and Bluetooth media keys | ✅ |

✅ done

¹ Saving a playlist requires NetEase's anti-bot check, which a native client may fail; you'll be told to do it in the mobile app if so. Unsaving always works.

## Platforms

| Platform | Status | Notes |
|---|---|---|
| Linux (x86_64) | ✅ available | `.deb`, AppImage and a generic tarball for Ubuntu 22.04 / Debian 12 / Fedora 35 and later |
| CLI / terminal UI | ✅ available | No GUI needed; works on servers and over SSH |
| Windows 10 / 11 (incl. tablets) | ✅ available | Installer and portable zip, built by CI |
| macOS (Intel / Apple silicon) | ✅ available | Universal dmg built by CI, installable via Homebrew; unsigned, remove quarantine on first launch |
| Android | ✅ available | Background playback and media keys, signed release APKs built by CI (head units not supported) |

## Getting started

Grab the package for your platform from **[Releases](https://github.com/oroiteS/YetEaseMusic/releases/latest)**:

| Platform | File |
|---|---|
| Ubuntu / Debian | `yetease-music_<version>_amd64.deb` – double-click, or `sudo apt install ./yetease-music_*.deb` |
| Any Linux (no install) | `yetease-music-<version>-x86_64.AppImage` – make it executable (`chmod +x`, or Properties → Allow executing) and run it |
| Other Linux | `yetease-music-<version>-linux-x86_64.tar.gz` – extract and run `./install.sh` to add it to your app menu |
| Windows | `yetease-music-<version>-windows-x64-setup.exe` (a portable zip is also provided) |
| macOS | `yetease-music-<version>-macos-universal.dmg` |
| Android | `yetease-music-<version>-android-universal.apk` (pick this if unsure about your CPU) |

Once installed, you don't need to come back here: the app checks for new versions at startup (turn it off or check manually under *Settings → About*), then downloads, verifies and updates in place using the same install method – a deb upgrades as a deb, an AppImage is replaced where it is, the tarball install goes back to the same folder, and the Windows installer upgrades silently. macOS downloads and opens the dmg; Android hands the apk to the system installer.

Android upgrades require the same signing key and a higher version code. Before the first release, run `tools/android/create-release-key.sh` once and back up the key. Reuse it for subsequent releases. Use increasing `vX.Y.Z` tags with Y and Z each in the range 0–99. An APK signed with a different key, including a debug key, cannot be upgraded in place to this build.

### macOS (Homebrew)

Install and upgrade via [oroiteS/homebrew-tap](https://github.com/oroiteS/homebrew-tap) (macOS 12 Monterey+, Apple Silicon & Intel universal):

```bash
brew install --cask oroiteS/tap/yetease-music
xattr -dr com.apple.quarantine "/Applications/YetEase Music.app"
```

> The app is not notarized by Apple; run the `xattr` command once after installing to clear Gatekeeper quarantine before first launch.

To build it yourself, see **[doc/building.md](doc/building.md)**.

The CLI (bundled in the .deb, also available separately):

```bash
yetease login                     # QR-code login
yetease tui                       # full-screen terminal UI
yetease search yesterday          # search songs
yetease play yesterday once more  # search and play the first hit
yetease daily --play              # play today's picks
```

## FAQ

**Nothing plays when I'm abroad or behind a global proxy?**
NetEase rejects overseas IPs for licensing reasons. Turn on *Settings → Network → Overseas mode* (on by default).

**Can I play greyed-out (unlicensed) songs?**
No. YetEase only uses audio served by NetEase itself and bundles no third-party sources.

**Desktop lyrics won't stay on top under GNOME?**
GNOME on Wayland doesn't let apps keep their own windows on top. Press Alt+Space on the lyrics window and choose "Always on Top". X11, Windows and macOS keep it on top automatically.

**How do I report a bug?**
*Settings → Feedback → Export logs*, then attach the file to an [issue](https://github.com/oroiteS/YetEaseMusic/issues/new). Login credentials are stripped from exported logs.

**What about VIP songs?**
Log in with a VIP account to play them according to its entitlements; otherwise only previews are available.

## Acknowledgements

- [Gloridust/YetEaseMusic](https://github.com/Gloridust/YetEaseMusic) – the upstream repository this fork is based on;
- [NeteaseCloudMusicApiEnhanced/api-enhanced](https://github.com/NeteaseCloudMusicApiEnhanced/api-enhanced) – the de-facto protocol reference and this project's main source of truth;
- [Binaryify/NeteaseCloudMusicApi](https://github.com/Binaryify/NeteaseCloudMusicApi) – where it all started;
- [qier222/YesPlayMusic](https://github.com/qier222/YesPlayMusic) – proof that a third-party client can look great;
- [SPlayer-Dev/ncm-api-rs](https://github.com/SPlayer-Dev/ncm-api-rs), [two-mountains/ncmapi-rs](https://github.com/two-mountains/ncmapi-rs) – Rust references;
- [Symphonia](https://github.com/pdeljanov/Symphonia), [cpal](https://github.com/RustAudio/cpal), [flutter_rust_bridge](https://github.com/fzyzcjy/flutter_rust_bridge), [Flutter](https://flutter.dev).

## Disclaimer

YetEase Music is an unofficial third-party client and is not affiliated with NetEase, Inc. or NetEase Cloud Music. It is provided for learning and personal use only. All music content belongs to NetEase Cloud Music and the respective rights holders. Please support the artists.

## License

[MIT](LICENSE)
