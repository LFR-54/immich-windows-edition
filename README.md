<p align="center">
  <img src="docs/guide/images/logo.svg" width="128" height="128" alt="">
</p>

<h1 align="center">Immich Windows Edition</h1>

<p align="center"><b>English</b> · <a href="README.fr.md">Français</a></p>

<p align="center">
  <b>Your Immich photo server, running natively on Windows 11.</b>
</p>

<p align="center">
  <a href="https://github.com/LFR-54/immich-windows-edition/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/LFR-54/immich-windows-edition?label=version&color=4250AF"></a>
  <img alt="Windows 11, x64" src="https://img.shields.io/badge/Windows-11%20·%20x64-0078D4">
  <img alt="Based on Immich 4.0.1" src="https://img.shields.io/badge/Immich-4.0.1-4250AF">
  <a href="LICENSE"><img alt="AGPL-3.0 License" src="https://img.shields.io/badge/license-AGPL--3.0-2EA44F"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/home-dark.png">
    <img src="docs/images/home-light.png" width="920" alt="Home page of the control panel: server running, memory, processor, free space, last backup and last copy">
  </picture>
</p>

Immich Windows Edition runs the [Immich](https://immich.app) server directly on your PC: one installer, an icon near the clock and a control panel. No Docker, no WSL, no virtual machine. You use it in a browser or with the Immich mobile app, as on any other Immich server.

> [!NOTE]
> Unofficial project, not affiliated with the Immich team or FUTO. For a problem with this edition, [open an issue here](https://github.com/LFR-54/immich-windows-edition/issues), not on the Immich repository.

## Features

- **The real Immich server.** Same website, same mobile apps and same database as Immich 4.0.1.
- **One installer.** PostgreSQL, Valkey, FFmpeg and Node come with it. Installing needs no administrator rights.
- **Near the clock.** Open, start, stop or restart the server, or pause background work, from the notification area.
- **Resources under control.** Processor and memory limits, working hours, and an automatic pause when the PC runs short of memory or disk space.
- **Daily backups.** Albums, faces, accounts and settings every night, and before every update. Restored from the panel, or exported, encrypted, to another PC.
- **A copy elsewhere.** Photos and backups copied every day to another drive, or to a cloud mounted as a drive.
- **Signed updates.** Found and installed from the panel. The new version is tested first; if it fails, the previous one comes back with your data.
- **Clouds and NAS.** A folder on RaiDrive or a network drive becomes an external library. The originals are never modified, and the program reads as little as it can.
- **Photos stored on a cloud.** What you send to Immich, and the converted videos, can live on that drive. The PC only keeps a cache, whose size you choose.
- **A clear view of what happens.** Each step of a start, a stop or an update, with its duration.
- **Start over.** Immich can be reset from Settings, after a backup, with or without the photos.
- **Windows alerts.** Drive almost full, incomplete copy, new version.
- **English or French.** Chosen when you install, and changed at any time in Settings.
- **Private.** No online account, no server in between, no telemetry.

## What's inside

| Part | Version |
| --- | --- |
| **Server and website** | Immich 4.0.1, with the [Windows patches](server/patches) |
| **Database** | PostgreSQL 19, pgvector 1.0 |
| **Job queue** | Valkey 9.1.5 |
| **Photos and videos** | libvips, ExifTool, jellyfin-ffmpeg 8.1.3-2 |
| **Faces and search by description** | Python 3.14 and ONNX Runtime, off until you turn them on |

## Screenshots

<table>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/setup-dark.png">
  <img src="docs/images/setup-light.png" alt="Installer: data folder, application folder, start with Windows">
</picture>
      <p align="center"><b>Installer</b><br><sub>One page, in English or French</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/start-dark.png">
  <img src="docs/images/start-light.png" alt="Home page while Immich starts">
</picture>
      <p align="center"><b>Starting</b><br><sub>Each step of a start or a stop, with the time it takes</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/resources-dark.png">
  <img src="docs/images/resources-light.png" alt="Resources page">
</picture>
      <p align="center"><b>Resources</b><br><sub>Processor and memory over the last ten minutes, limits and working hours</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/backups-dark.png">
  <img src="docs/images/backups-light.png" alt="Backups page">
</picture>
      <p align="center"><b>Backups</b><br><sub>Daily backup, copy to another drive or a cloud, restore</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/sharing-dark.png">
  <img src="docs/images/sharing-light.png" alt="Sharing page">
</picture>
      <p align="center"><b>Sharing</b><br><sub>Addresses, local network, mobile app and remote access</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/notes-dark.png">
  <img src="docs/images/notes-light.png" alt="Release notes page">
</picture>
      <p align="center"><b>Release notes</b><br><sub>What changes in each version, inside the program</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/updates-dark.png">
  <img src="docs/images/updates-light.png" alt="Updates page">
</picture>
      <p align="center"><b>Updates</b><br><sub>Daily check, and a way back to the previous version</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/restore-dark.png">
  <img src="docs/images/restore-light.png" alt="Restoring a backup">
</picture>
      <p align="center"><b>Restoring a backup</b><br><sub>The current database is backed up first</sub></p>
    </td>
  </tr>
</table>

The curves were recorded on a real server: ten minutes, during which it received 40 photos, 10 RAW files and 4 videos. The other values are sample data.

## Requirements

- Windows 11, 64-bit.
- 2 GB of disk space for the program and 3 GB for the data, plus room for your photos.
- 0.5 to 1 GB of memory for the server at rest, and more while it converts videos or analyzes photos.
- [Visual C++ (x64)](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist), only for faces and search by description. If it is missing, the panel offers to download it.

## Install

1. Download `Immich-Windows-Edition-4.0.1.1-x64.exe` from the [latest release](https://github.com/LFR-54/immich-windows-edition/releases/latest) and run it.
2. Windows may say that it protected your PC: it does not know this program yet. Click **More info**, then **Run anyway**.
3. Choose your language, then where to keep the data: an NTFS drive of this PC, not a cloud or a network drive. The photos can move to a cloud later.

Version 4.0.1.1 is newer than 4.0.1-5 and 4.0.1.6: the last number starts again from 1 with this release. Those two versions do not see it in **Updates**. Run its installer over them once: your library stays in place.

## Getting started

1. Click the Immich icon near the clock: the control panel opens.
2. Click **Create the account**. This first account is the administrator. Until it exists, Immich stays closed to the local network.
3. To use it from a phone, turn on **Other devices on the network** on the **Sharing** page, then type the **Local network** address in the Immich app.
4. On the **Backups** page, choose a **Copy folder** on another drive or a cloud. Without a copy, a drive failure takes your photos away.

The [user guide](docs/guide/english.html) covers the rest. It opens from **Settings**, **User guide**.

## Photos on a cloud or a NAS

Mount the cloud as a drive, with RaiDrive for example. It can then serve in two ways, together or not.

**Show the photos that are already there.** In Immich, open **Administration**, **External Libraries**, **Create Library**, and add a folder of this drive. The program:

- reads the preview inside RAW files and the beginning of videos when it can, instead of the whole files;
- never changes or erases an original, even when the photo is deleted in Immich;
- keeps the thumbnails visible while the drive is disconnected.

**Store there what you send to Immich.** In **Settings**, under **Photos and videos**, choose the **Storage folder**.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/storage-dark.png">
  <img src="docs/images/storage-light.png" alt="Settings: storage folder, files being sent, cache on this computer">
</picture>
</p>

The program:

- keeps a new photo or a converted video on the PC first, so that it can be watched at once, then sends it, reads it back and compares it;
- frees the space on the PC only after that, once the cache goes over the size you chose;
- keeps the database and the small thumbnails on the PC, and copies the daily backups to the drive, or to the copy folder if there is one;
- also erases from the drive what you delete for good in Immich;
- goes on working while the drive is away; the originals come back with it.

With this second way, the drive holds the only copy of your photos. To keep a second one, choose a folder of another cloud in **Backups**: everything is copied there, even what has already left the PC. The program checks what the drive gives back. It cannot know when RaiDrive has finished sending a file to the cloud.

## Remote access

Do not open Immich's port on your router. The **Sharing** page gives the line to copy for [Tailscale](https://tailscale.com), [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/) or [Caddy](https://caddyserver.com), which encrypt the connection.

## Good to know

- Immich starts when you sign in to Windows, and stops when you sign out.
- Videos are converted by the processor. No graphics card is used.
- FUTO Backups, Immich's own backup module, is removed: it does not work on Windows and its license is non-commercial.
- The face recognition models that Immich downloads are for non-commercial research only.

## Uninstall

Open Windows **Settings › Apps › Installed apps** and uninstall Immich Windows Edition. Your photos, albums and backups stay on the drive, unless you ask to erase them: this takes two confirmations.

## Build

| Folder | Contents |
| --- | --- |
| [server](server/README.md) | Windows patches for Immich's server and website |
| [ml](ml/README.md) | Faces and search by description |
| [host](host/README.md) | Tray icon and supervisor, in Rust |
| [panel](panel/README.md) | Control panel, in C# and WPF |
| [installer](installer/README.md) | Installer and release tools |
| [tests](tests) | Test benches, which run real installations |
| [docs/guide](docs/guide) | User guide shipped with the program |

Build them in this order, with portable tools: Node 26.15.1, pnpm, MSYS2 (CLANG64), Rust for `x86_64-pc-windows-gnullvm`, the .NET 10 SDK and Inno Setup 7.1.1. Each folder explains its own commands.

## Contributors

- **[LFR-54](https://github.com/LFR-54)**: the idea, the decisions and the tests on a real server.
- **[Claude](https://github.com/claude)**, by Anthropic: the host, the panel, the storage on a cloud and their tests.
- **[Codex](https://github.com/codex)**, by OpenAI: the server patches, image recognition, the installer and the website tests.

## Made with AI

The code, the tests and the documentation of this edition are written by two AI models, which also review each other's work. LFR-54 decides what it does, and uses it.

| Model | Working time |
| --- | --- |
| **Claude Opus 5.6** | about 30 hours |
| **GPT-6.3 Astra** | about 16 hours |

These times come from the session logs, from the start of the project to version 4.0.1.1. Breaks of more than 15 minutes are left out.

## License

Immich Windows Edition is under the [AGPL-3.0](LICENSE), like Immich. [SOURCES.md](SOURCES.md) says where to find the source code of every component, and their licenses are in the `licences` folder of the program.

The Immich name and logo belong to [FUTO](https://futo.org). Here they refer to the software this edition runs.
