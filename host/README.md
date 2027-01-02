# The host: `ImmichWindowsEdition.exe`

A single Rust program with three dependencies (`serde`, `serde_json`, `windows`). It shows the tray icon, starts and watches PostgreSQL, Valkey, the two roles of Immich and the AI, applies the limits, backs up and updates. It uses 2.4 MiB when idle.

## Building and checking

Toolchain: MSYS2 CLANG64 and Rust 1.101, target `x86_64-pc-windows-gnullvm`. No Visual Studio.

```powershell
$env:PATH = 'C:\iwe\msys64\clang64\bin;' + $env:PATH
$env:CARGO_HOME = 'C:\iwe\cargo'
cargo test
cargo build --release --target-dir C:\iwe\build\target-host
```

`ImmichWindowsEdition.exe --help` lists every command. `--root` and `--data` point to another program or other data: two data folders are two installations, which do not disturb each other.

## Where to find what

| File | Role |
|---|---|
| `main.rs`, `cli.rs`, `tray.rs`, `panel.rs` | Entry points: command line, icon and menu, opening the panel |
| `stack.rs`, `stack/upkeep.rs`, `stack/errands.rs` | Supervisor, on a single thread: startup order, health, restarts, pauses, alerts; backups, restores, updates; what runs on its own once a day |
| `process.rs`, `job.rs` | Starting a process, Windows jobs and their limits |
| `machine.rs`, `drives.rs`, `firewall.rs`, `autostart.rs` | What Windows reports: memory, processor, free space, drives, firewall, startup |
| `postgres.rs`, `valkey.rs`, `immich.rs`, `ml.rs` | One file per service: settings, environment, signs of life |
| `pipe.rs`, `status.rs`, `settings.rs` | Named pipe, published status, settings |
| `language.rs` | French or English |
| `backup.rs`, `crypto.rs`, `update.rs` | Backup, encrypted export, moving from one version to the next |
| `copies.rs`, `swap.rs` | Copy of the photos and backups to another folder; replacing a file without ever losing the old one |
| `store.rs`, `mover.rs`, `stack/storage.rs` | Library kept in a folder of another drive, with a small cache here |
| `reset.rs` | Starting over: erasing the accounts and albums, setting the photos aside |
| `former.rs` | Names used up to 4.0.1.6 |
| `secrets.rs`, `access.rs`, `logs.rs` | Internal passwords, folder permissions, logs without secrets |
| `layout.rs`, `alias.rs`, `files.rs`, `json.rs`, `http.rs`, `digest.rs`, `product.rs` | Locations, accent-free paths for PostgreSQL, small tools |

Always start a program through `process.rs`, never through `std::process::Command`: the latter hands the newcomer everything the host holds open at that moment, and a pipe with a copy left in another process never closes. This is why 4.0.1.4 did not start.

## The channel

One JSON line per request, one per answer, on `\\.\pipe\iwe-<digest of the data folder>`, reserved for the user's Windows account.

Up to 4.0.1.6, the project was called "Vitrine" and that name was everywhere in the data folder: settings, PostgreSQL role, markers, log. `former.rs` is the only file that still knows it. It renames the files once and for all at the first start, and gives the PostgreSQL role the name that the server about to start expects: when an update fails, this same host runs the older server again, and speaks to it in its own words.

```json
{"cmd":"save","settings":{"limits":{"cpuPercent":40}}}
{"ok":true,"data":null}
```

The icon, the panel, the command line and the tests all go through it. The commands are in `execute` (`pipe.rs`), the status in `status.rs`, the settings in `settings.rs`. The panel uses the same names: `panel/Status.cs` and `panel/Settings.cs`.

The exchange with the Immich server is described in [server/README.md](../server/README.md).

## Copying the photos

Every day, after the backup, even one put off until Immich is quiet, `copy.folder` receives the photos sent to Immich and the backups. Thumbnails and converted videos are left out: Immich makes them again.

- **A separate process.** The host starts its own program again with `copy-files`. A cloud that stops answering only blocks that process, and the host stops it after two hours of silence. It runs at low priority.
- **A photo deleted in Immich stays over there.** Only old automatic backups are erased, once a week, and only when the whole copy succeeded.
- **The list `config\copie.liste`** remembers what has been copied: each day, only new files touch the cloud. Once a week, and on request, the whole folder is read again and whatever is missing comes back. A refused file is marked there and tried again every day. An interrupted check, or a damaged line, causes everything to be read again. An unreadable list stops the copy and is reported: treating it as empty would send everything again.
- **An existing file is never opened for writing** (`swap.rs`). Its replacement is written beside it, under a random name noted in `config\copie.encours`, then takes its place. After an interruption, the next copy erases this temporary file or puts the old one back; if it cannot, it writes nothing there and reports it. An unreadable journal stops everything: it alone knows where the old file is kept safe. A read-only file is not replaced, and is reported.
- **A truncated file** is smaller than the original: it is copied again next time.
- **A file that changes while being copied** is tried again at the end, for five minutes. If it still changes, the copy is reported as incomplete.
- **A backup arrives in a new folder.** It is checked against its digest before leaving, and its manifest arrives last, in one piece. An existing folder of that name is never filled: it is reported, unless it is empty. If interrupted, it is erased and made again, provided the randomly named proof file created with it is still there: a folder created by someone else under the same name is left alone. At the end, every backup from here must be over there, complete.
- **Before erasing an old one**, all those to be kept are read in full, here and over there. A damaged one does not count and is reported. Reading seven backups on a cloud means downloading them, so this only happens once a week, and they pile up until then. Those still present here are not erased there. Whatever can be repaired is repaired first; a single failed repair suspends the erasing. The manifest goes last, so that an interrupted deletion finishes next time.
- **With a [library on another drive](#the-library-on-another-drive)**, an original is copied before it leaves this computer. Those that had left before this copy was chosen are fetched from over there. Nothing remembers that this has been done: before each copy, the host lists every original from the database, and the copy takes those it does not have. On a large library this takes days: every hour, what has arrived here meanwhile is copied first. At the end, the host asks the database again. An original that is neither in the copy nor here causes a second pass, since Immich may have just renamed it; if it is still missing, the copy is reported as incomplete.
- **Each line of `copie.liste` names the photo the file belongs to.** When a photo is deleted, Immich can give its name to another one: the file is then copied again.
- **A file that we did not copy ourselves** and that has the right name and size, for example in the folder of an earlier installation, is only accepted if its first and last 64 KB are the same.
- **A backup made during a long copy** is taken by another copy, started just after.
- **Only one copy at a time**, through `config\copie.verrou`.
- **A photo that cannot be copied does not hold back the backups**: a database stored elsewhere with one photo missing is better than no database. The copy is reported as incomplete and no old backup is erased.
- **Over there, a photo is checked by its presence and size**, not by its content: reading the whole library again would mean downloading it. The date is used to see what changed here. A photo damaged over there without a change in size goes unnoticed.
- **Links and junctions are not followed**, neither here nor over there. They are reported, and a copy folder leading to the data, the backups or the remote storage is refused. The check is repeated before each file is written. Only `media`, here, may be a junction: that is how photos are moved to another drive.
- **A missing folder is never created**, even if it disappears during a copy: a missing drive letter does not fill the Windows drive.
- **A nearly full drive makes it wait**, one hour at most: a cloud keeps on the drive what it has not sent yet.

## The library on another drive

With `store.folder`, the library lives in a folder of another drive, usually a cloud mounted by RaiDrive, and this computer only keeps a cache of `store.cacheMb`.

- **Immich always writes here.** A video being converted, a photo just received, are read from this computer. Nothing waits for the cloud.
- **A separate process**, `mover.rs`, like the copy and for the same reason. It sends what is finished, reads it again over there and compares the digests. Only then is the file noted as sent.
- **A file leaves only when the cache is too full**: converted videos and originals first, the oldest first, large previews last. Small thumbnails, faces, profiles and sidecars never leave.
- **Same path over there.** The database does not know anything about it: the server looks here first, then there ([patch 32](../server/README.md#a-library-on-another-drive)).
- **A mark**, `.immich-windows-edition-store.json`, carries the identifier of the library. A missing mark means that the drive is not there, never that the photos are gone. Nothing is written and nothing leaves without it.
- **A folder that already has a mark** is only taken over if the user says so. This is how a library is found again after a reinstallation.
- **The backups go there too**, through the daily copy, when no copy folder is chosen. The photos do not: they are already there. With a copy folder, on another drive, the copy is the usual one, and an original only leaves the cache once it is in it.
- **Coming back** fetches everything into `media` and checks it, then asks the database whether an original is missing. If none is, the folder is forgotten. Otherwise the storage stays in use and the user decides: a file erased in the cloud must not pass for one erased in Immich. What is over there stays.

What a provider has really sent is out of reach: the program reads back what the drive gives, and the drive may answer from its own cache.

## Looking for a new version

Once a day, the host runs `panel\ImmichWindowsEditionPanel.exe --latest`. The panel checks the signature and answers with a number; the host announces it once and keeps it in `config\recherche.json`. The address is `Product.Feed`, in `panel/Place.cs`.

Backup, copy and search wait ten minutes after opening: when Windows starts, the computer is already busy enough.

## Both languages

Each text is written in both languages where it is used: `pick("Arrêté", "Stopped")`, or `say!("port {port} occupé", "port {port} in use")` when it contains values. There is no separate translation file to maintain. The `language` setting is `fr` or `en`; without it, the host uses the display language of Windows, and English if that is not French. The change is immediate and restarts nothing; a failure or an announcement already shown keeps its language. A restore follows the language of the backup, and keeps the current one if it has none. Immich's web interface has its own setting.

## Settings without a page in the panel

They are changed in `config\settings.json`, or with `ImmichWindowsEdition.exe set path=value` while the host is running.

| Setting | Default | Effect |
|---|---:|---|
| `limits.minCommitMb` | 2048 | Jobs are paused below this amount of memory still available to commit |
| `limits.minDiskMb` | 5120 | Same pause below this free space, on the data drive or the Windows drive, with an alert |
| `ports.postgres`, `ports.valkey`, `ports.ml` | 22832 to 22834 | Internal ports, always on `127.0.0.1` |
| `update.feed` | empty | Another place to look for versions, an `https` address or a folder. Used by the tests |

`config\immich.json`, if it exists, freezes the configuration of Immich as `IMMICH_CONFIG_FILE` does.

## Icons

`assets/immich-logo.svg` is the official logo, copied as is from `design/` in the sources of Immich. `assets/make-icons.mjs` makes the five `.ico` files of the program and the three images of the installer from it. Change a color or a badge in this script, never in an image.

```powershell
$env:PATH = 'C:\iwe\msys64\clang64\bin;' + $env:PATH
node host\assets\make-icons.mjs C:\iwe\msys64\clang64\bin\rsvg-convert.exe C:\iwe\build\icons
```

## Tests

`cargo test` covers the rules. The benches in `tests/host` run the real stack in a new folder, on `127.0.0.1` and free ports, and measure processes and memory as Windows reports them, not as the host does.

```powershell
node tests\host\stop.mjs C:\iwe\build\stage-dev C:\iwe\test-stop
```

| Bench | What it proves |
|---|---|
| `stop` | Clean stop at every stage, no process left behind, forgotten password, lost secrets |
| `limits` | Processor limits and pauses during a real 4K conversion |
| `failures` | Each process killed: it comes back on its own, no photo lost |
| `backups`, `transfer` | Back up, restore, export to another computer, refuse a damaged file |
| `copy` | Copy identical to the byte, stopped, cut, resumed, cloud unplugged; then everything lost, and everything recovered |
| `alerts` | Drive nearly full: one alert per episode, copy waiting |
| `daily` | Backup, copy and search start on their own, in this order, only once. Twelve minutes |
| `update` | Healthy new version adopted, bad version refused, return to the previous one |
| `startup` | Times of the first start and of the next ones, and the steps announced |
| `former` | Data of 4.0.1.6 taken over under the new names, and the way back |
| `reset` | Start over, with the photos set aside or erased |
| `storage` | Library on another drive: sent, verified, cache kept small, drive unplugged, library taken over, and back |
| `rescue` | This computer lost: a new installation takes over the storage, another one starts from the copy |
| `opening` | Icon and panel opened together while an update is waiting, as right after the installer |
| `paths` | Program and data under accented names |
| `network` | Closed without an administrator or without a firewall rule |
| `icon`, `language` | The icon and every entry of its menu; switching between French and English while running |
| `ai`, `ai-crashes` | AI on demand, stopped when idle, recovery after a failure |
| `remote` | A small folder on a real remote drive: times, space used by its cache, originals untouched |

`record` is not a test: it records ten minutes of real activity, which the screenshots of the panel show.

The first comment of each file gives its arguments.
