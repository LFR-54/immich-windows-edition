<p align="center"><img src="docs/guide/images/logo.svg" width="96" alt=""></p>

<h1 align="center">Immich Windows Edition</h1>

<p align="center">Immich 4.0.1 on Windows 11, without Docker, WSL or virtualization.</p>

<p align="center"><a href="README.md">Français</a> · <b>English</b></p>

![Home page of the panel](docs/guide/images/home-light.png)

> Independent, **unofficial** project, not affiliated with the [Immich](https://immich.app) team. For a problem with this edition, write here, not to them.

## Install

You need 64-bit Windows 11 and 3 GB of disk, plus the room for your photos. Administrator rights are not needed.

1. Download `Immich-Windows-Edition-…-x64.exe` from the [latest release](../../releases/latest).
2. Run it. If Windows says that it protected your PC, click **More info**, then **Run anyway**: the installer has no paid certificate.
3. Click the flower near the clock, then **Create the account**.

The user guide opens from **Settings**. Later versions are announced and installed from the panel.

## What it does

- **The real Immich server**: same website, same mobile apps, same database.
- **An icon near the clock**: open, start, stop, restart, pause background work.
- **A Windows 11 panel**, light or dark, in English or French.
- **Resources under control**: processor and memory limits, working hours, a pause when the computer runs short.
- **Backups** every night, and a copy of your photos to another drive or to a cloud mounted as a drive.
- **Signed updates**: the new version is tried next to the old one, which comes back by itself if something fails.
- **Your remote folders**: a cloud or a NAS is added as an external library. The program reads as little as possible and never changes the originals.

## Before you begin

- Immich starts when you sign in to Windows, and stops when you sign out.
- Videos are converted by the processor. No graphics card is used.
- FUTO Backups, Immich's backup module, is removed: it does not work on Windows and its license is non-commercial.
- Faces and search by description, off by default, need [Visual C++ (x64)](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist) from Microsoft. Many computers already have it; otherwise, the panel offers to download it, and installing it requires administrator rights.
- The face recognition models, which Immich downloads if you turn the feature on, are for non-commercial research only.
- Always keep a second copy of your photos.

## The code

Code, comments and developer notes are in French.

| Folder | Contents |
|---|---|
| [host](host/README.md) | The icon and the supervisor, in Rust |
| [panel](panel/README.md) | The panel, in C# and WPF |
| [server](server/README.md) | The Windows patches for Immich's server and website |
| [ml](ml/README.md) | Image recognition |
| [installer](installer/README.md) | The installer and the release tools |
| [tests](tests) | Test benches, which run real installations |
| [docs/guide](docs/guide) | The user guide shipped with the program |

Everything is built with portable tools: MSYS2 (CLANG64), Rust `x86_64-pc-windows-gnullvm`, .NET 10 SDK, Node 26.15.1, pnpm, Inno Setup 7.1.1. Build the server first, then image recognition, the host, the panel and the installer.

Shipped with the program: Node 26.15.1, PostgreSQL 19 and pgvector 1.0, Valkey 9.1.5, jellyfin-ffmpeg 8.1.3-2, ExifTool, Python 3.14.

## Contributors

This project was written by two AIs that review each other, for a person who decides and tries things out.

- **[Claude](https://github.com/claude)** (Anthropic): the host, the panel and their tests.
- **[Codex](https://github.com/codex)** (OpenAI): the server, image recognition, the installer and the website tests.

The Immich project does not accept contributions written by AI: nothing from here is sent to them.

## License

[AGPL-3.0](LICENSE), like Immich. The licenses of the components are in `licences`, next to the program. [SOURCES.md](SOURCES.md) says where to find their source code.

The Immich name and logo belong to [FUTO](https://futo.org). Here they refer to the software this edition runs.

Immich, its name and its logo belong to their authors.
