<div align="center">

<img src="assets/logo/rewarp-app-icon.svg" alt="Rewarp icon" width="96" />

# Rewarp

A fast, lightweight game clipper for Windows, written in Rust.<br />
No account. No ads. No tracking.

<a href="https://github.com/reqonn/Rewarp/releases/latest"><img src="https://img.shields.io/github/v/release/reqonn/Rewarp?label=release&color=5c9e0e" alt="Latest version" height="22" /></a>
<a href="https://github.com/reqonn/Rewarp/releases"><img src="https://img.shields.io/github/downloads/reqonn/Rewarp/total?label=downloads&color=1f8fc4" alt="Downloads" height="22" /></a>
<a href="https://rewarp.app"><img src="https://img.shields.io/badge/website-rewarp.app-7a56c9" alt="Website: rewarp.app" height="22" /></a>
<a href="https://discord.gg/jTRsPrsqxh"><img src="https://img.shields.io/badge/Discord-Join-5865F2?logo=discord&logoColor=white" alt="Join the Discord" height="22" /></a>
<a href="https://github.com/reqonn/Rewarp"><img src="https://img.shields.io/github/stars/reqonn/Rewarp?style=flat&label=stars&logo=github&logoColor=white&color=e0a100" alt="Star on GitHub" height="22" /></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/license-GPLv3-3a3a40" alt="License: GPL v3" height="22" /></a>

[Website](https://rewarp.app) · [Install](#install) · [Features](#features) · [Keys](#keys) · [Compare](#rewarp-vs-other-clipping-apps) · [FAQ](#faq) · [Build](CONTRIBUTING.md#build-it)

<img src="docs/images/home.png" alt="Rewarp: the home page with your latest clips" width="100%" />

<a href="https://apps.microsoft.com/detail/9PHSC4N4824L"><img src="https://get.microsoft.com/images/en-us%20dark.svg" alt="Get Rewarp from the Microsoft Store" width="260" /></a>

</div>

## Features

- **Instant clips:** save the last 15 seconds to 30 minutes, or record a whole session
- **Any game:** full screen, borderless or windowed
- **Light:** closing the window frees its memory. Only a small recorder stays, and your graphics card does the recording
- **Snipping tool:** screenshots and recordings of any part of your screen, with a photo editor
- **Your limits:** set how much memory and processor Rewarp may use
- **Library:** sorted by game, with folders, favorites and search
- **Separate sound tracks:** game, microphone and other apps
- **Small files:** choose a size and the clip fits
- **Your own cloud storage:** upload clips to Cloudflare R2, Backblaze B2, Amazon S3 or any other S3 storage, and share a link
- **Safe:** Trash, automatic backups and crash recovery

### Video editor

Several tracks, text, emoji, music, pictures, drawings, speed and colors. Upright videos for
TikTok and Shorts in one click.

<img src="docs/images/editor.png" alt="The video editor" width="100%" />

### Snipping tool

Press <kbd>F7</kbd> and pick an area, a window or the whole screen. Take a picture, record it, or
copy the text in it. If you like, it opens with <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>S</kbd> too.

<img src="docs/images/snipping-tool.png" alt="The snipping tool: a bar with photo, video and copy text, and a window marked in green" width="100%" />

### Photo editor

Draw on layers, add text, arrows and emoji, blur names, crop. Your original is
kept.

<img src="docs/images/photo-editor.png" alt="The photo editor: a screenshot of a win with a Clipped with Rewarp tag" width="100%" />

### Viewer

Watch, trim and share.

<img src="docs/images/viewer.png" alt="Watching and trimming a clip" width="100%" />

## Install

<p>
<a href="https://apps.microsoft.com/detail/9PHSC4N4824L"><img src="docs/images/install-store.png" alt="Get Rewarp from the Microsoft Store" width="32%" /></a>
<a href="https://github.com/reqonn/Rewarp/releases/latest/download/Rewarp-Store-x64.msix"><img src="docs/images/install-msix.png" alt="Download the Store version as a file: .msix, signed" width="32%" /></a>
<a href="https://github.com/reqonn/Rewarp/releases/latest/download/Rewarp-Setup-x64.exe"><img src="docs/images/install-setup.png" alt="Download the Setup file: .exe, not signed" width="32%" /></a>
</p>

You need Windows 11 and a graphics card from NVIDIA, AMD or Intel.

[All releases](https://github.com/reqonn/Rewarp/releases) · [Virus scans](https://github.com/reqonn/Rewarp/releases/latest) · [Website](https://rewarp.app) · [Get help](https://discord.gg/jTRsPrsqxh)

If Windows shows a warning for the Setup file, choose **More info**, then **Run anyway**.

### Switch to the Store version

1. Remove Rewarp in the Windows settings. Choose **Yes** when it asks to keep your settings.
2. Install Rewarp from the [Microsoft Store](https://apps.microsoft.com/detail/9PHSC4N4824L) and open it.

Your clips and settings are still there.

## Keys

| Key | What it does |
| :---: | --- |
| <kbd>F8</kbd> | Save a clip |
| <kbd>F9</kbd> | Mark a moment |
| <kbd>F10</kbd> | Start or stop recording |
| <kbd>F7</kbd> | Open the snipping tool |
| <kbd>Ctrl</kbd> + <kbd>F7</kbd> | Take one of the whole screen at once |
| <kbd>Ctrl</kbd> + <kbd>M</kbd> | Microphone on or off |

All of them can be changed in the settings.

## Rewarp vs other clipping apps

| | Rewarp | Medal | Insights | Outplayed | NVIDIA App | OBS |
| --- | :---: | :---: | :---: | :---: | :---: | :---: |
| No ads | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ |
| No paid plan | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ |
| No account needed | ✅ | ❌ | ❌ | ❌ | ✅ | ✅ |
| Share without a watermark | ✅ | ❌ | ✅ | ✅ | ✅ | ✅ |
| Open source | ✅ | ❌ | ❌ | ❌ | ❌ | ✅ |
| Any graphics card | ✅ | ✅ | ✅ | ✅ | ❌ | ✅ |
| Clip library | ✅ | ✅ | ✅ | ✅ | ✅ | ❌ |
| Editor with several tracks | ✅ | ✅ | ❌ | ❌ | ❌ | ❌ |

<sub>The free versions, as of December 2026.</sub>

## Rebuilt from the ground up

<img src="docs/images/rebuilt.png" alt="Rebuilt from the ground up: 99% of the code is new or rewritten, 1% is from the original" width="100%" />

Rewarp is inspired by [BioBuch's Rewind](https://github.com/BioBuch/Rewind).
It started from that code, and nearly all of it has been written new since. Thank you, BioBuch.

<div align="center">

## Comparison to Rewind V1 by BioBuch

<img src="docs/images/v1-home.png" alt="Home page: Rewind V1 by BioBuch on the left, Rewarp on the right" width="100%" />

<details>
<summary><b>Show everything</b></summary>
<br />

### Library

<img src="docs/images/v1-library.png" alt="Library: Rewind V1 by BioBuch on the left, Rewarp on the right" width="100%" />

### Player

<img src="docs/images/v1-player.png" alt="Clip player: Rewind V1 by BioBuch on the left, Rewarp on the right" width="100%" />

### Editor

<img src="docs/images/v1-editor.png" alt="Editor: Rewind V1 by BioBuch on the left, Rewarp on the right" width="100%" />

### Settings

<img src="docs/images/v1-settings.png" alt="Video settings: Rewind V1 by BioBuch on the left, Rewarp on the right" width="100%" />

<img src="docs/images/v1-audio.png" alt="Audio settings: Rewind V1 by BioBuch on the left, Rewarp on the right" width="100%" />

### New in ours

<img src="docs/images/v1-new-editor.png" alt="New: a video editor with text, emoji, music, drawings and several tracks" width="100%" />

<img src="docs/images/v1-new.png" alt="New: a photo editor, screenshots, settings for each game and every sound on its own" width="100%" />

### Side by side

| | V1 by BioBuch | Ours |
| --- | :---: | :---: |
| Longest clip | 5 min | 30 min |
| Trim and cut | ✅ | ✅ |
| Add text and music to a clip | ❌ | ✅ |
| Slow motion and speed up | ❌ | ✅ |
| Put several clips into one video | ❌ | ✅ |
| Save an edit and finish it later | ❌ | ✅ |
| Trash for deleted clips | ❌ | ✅ |
| Game icons without any setup | ❌ | ✅ |
| Different settings for each game | ❌ | ✅ |
| Removes background noise from your mic | ❌ | ✅ |
| Push to talk | ❌ | ✅ |
| Screenshots with a photo editor | ❌ | ✅ |
| Automatic backups | ❌ | ✅ |
| Keeps your recording after a crash | ❌ | ✅ |

</details>

</div>

## FAQ

<details>
<summary><b>Is it a good alternative to Medal, ShadowPlay or Outplayed?</b></summary>
<br />

Yes, if you want your clips on your own PC. Rewarp is a free and open source
instant replay app for Windows 11. Medal is the better choice if you want a
social feed and online hosting.

</details>

<details>
<summary><b>Can I get banned for using it?</b></summary>
<br />

Rewarp only records the picture Windows shows and never touches the game. Every
anti-cheat makes its own decisions though, so nobody can promise it for every game.

</details>

<details>
<summary><b>Will it slow down my game?</b></summary>
<br />

Your graphics card has its own part for making videos, and Rewarp uses that. When
you close the window, only a small recorder keeps running.

</details>

<details>
<summary><b>Where are my clips?</b></summary>
<br />

In a normal folder on your PC, as normal video files. You choose the folder.

</details>

<details>
<summary><b>Can I build it myself?</b></summary>
<br />

Yes, [here is how](CONTRIBUTING.md#build-it).

</details>

## Engineered with AI

[reqonn](https://github.com/reqonn) designs Rewarp, decides what goes in and tests
it in real games. Most of the code is written with AI, and every change goes
through automated tests and code review.

<div align="center">
<br />

Like Rewarp? A ⭐ helps others find it.

<a href="https://discord.gg/jTRsPrsqxh"><img src="https://img.shields.io/badge/Discord-1c1c1f?style=for-the-badge&logo=discord&logoColor=white" alt="Discord" height="30" /></a>
<a href="docs/PRIVACY.md"><img src="https://img.shields.io/badge/Privacy-1c1c1f?style=for-the-badge" alt="Privacy" height="30" /></a>
<a href="docs/CODE_SIGNING.md"><img src="https://img.shields.io/badge/Code%20signing-1c1c1f?style=for-the-badge" alt="Code signing" height="30" /></a>

<sub>Open source under the <a href="LICENSE">GPL v3</a> with <a href="NOTICE.md">extra terms</a>: keep the credit, use your own name and logo. Inspired by <a href="https://github.com/BioBuch/Rewind">BioBuch's Rewind</a>.<br />The games in the pictures belong to their makers. Kart pictures: STK dev team, <a href="https://creativecommons.org/licenses/by/3.0/">CC BY 3.0</a>. Veloren picture: Antimundo.</sub>

</div>
