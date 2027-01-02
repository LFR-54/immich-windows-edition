# Building the installer

The assembled folder is specific to Windows x64. The compiler is [Inno Setup 7.1.1 x64](https://github.com/jrsoftware/issrc/releases/tag/is-7_1_1) in portable mode. The assembly scripts make no network call.

## Number and images

- The version number is written in `release.txt`, and nowhere else. The scripts, the wizard and the tests read it.
- A number is `<version of Immich>.<version of this edition>`, and the last part starts again at 1 with each version of Immich. The very first ones were not numbered that way: `4.0.1-1` to `4.0.1-5`, then `4.0.1.6`, all older than `4.0.1.1`. `rank` in `setup.mjs`, `former::rank` in the host and `Release` in the panel know this order. `build.ps1` refuses `4.0.1.6`, already used: after `4.0.1.5` comes `4.0.1.7`.
- `images/light.png` and `images/dark.png` fill the whole window of the wizard, `images/logo.png` is for the choice of the language. All three come from `host/assets/make-icons.mjs`.
- `ChangesAssociations=yes` without any association: this is how Inno Setup asks Explorer to read the icons again. Without it, the old one would stay after an update.

## Inputs

- Provide the release build of the host, the eight version folders from the build computer and the local database of the MSYS2 packages that produced the DLLs. `-Stage` accepts a junction for each component. Links inside the components are not accepted. `-Server` replaces the `server` and `build` pair together. The `v8` cache is always rebuilt.
- Provide the self-contained `-Panel` folder and its license texts for the complete delivery. Its "User guide" link requires the guide. A working build can leave the panel out by using its own input inventory.
- To prepare the tools offline, check the Pyrsys B.V. signature and the SHA-256 `8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0` of `innosetup-7.1.1-x64.exe`, then run `/CURRENTUSER /PORTABLE=1 /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /NOICONS /DIR=C:\iwe\tools\inno`. [The published script](https://github.com/jrsoftware/issrc/blob/is-7_1_1/isportable.iss) turns off uninstallation and associations in portable mode.
- Build paths must be short. Use a new destination on NTFS and an ordinary user account. Warming up really starts PostgreSQL, Valkey and both Immich processes on ephemeral loopback ports, with a data folder under `scratch`. This folder must never enter the installer.

```powershell
.\installer\build.ps1 -Destination C:\work\output -Panel C:\work\panel
```

`-StageOnly` stops after the assembly and the cold start. `-TrialBuild` only creates "Immich Windows Edition Essai", with another AppId and a separate startup name. `test.ps1` uses this variant exclusively for installations. The tests require a new folder, the given corpus and Python 3.14 to drive the windows on a private desktop. The version meant for users has no switch for silent deletion.

```powershell
.\installer\test.ps1 -Bundle C:\work\output\ImmichWindowsEdition -Previous C:\work\delivered\ImmichWindowsEdition -Work C:\work\test -Photo C:\corpus\photo.jpg
```

`-Previous` is a program already delivered. The first installation comes from it, with its own installer rebuilt from the sources it carries: the update under test is then the one the user will go through, old panel and old launcher included. After the update and after the repair, the `panel` and `guide` folders must be identical, file by file, to those of `-Bundle`.

In the trial build, `IWE_TRIAL_APP` gives the only program folder accepted: a test never writes elsewhere by mistake. To look at the pages without waiting, `/DDraft` skips the compression.

## Checking the inputs

The normal mode checks the build Node before running it. For each selected tree, `assemble.mjs` computes the SHA-256 of the lines `relative_path + NUL + sha256_hex + LF`, sorted by path with forward slashes. The destination bytes are read again. Any difference in a component, a license or the inventory blocks the next step. Never run a partially checked folder. `compiler.json` pins the files of the compiler before ISCC is called. Checking by digest assumes that the repository and the preparation tools are trustworthy.

When a source changes, check its origin and signature upstream and rebuild the component from its sources. Generate a new candidate separately with `-Freeze -Lock C:\work\candidate.json` and the same arguments. This option cannot overwrite an old reference. Review the difference, the origins and the licenses before replacing `versions.json`. Pinning the inputs does not by itself make the installers identical byte for byte, mainly because of the V8 cache, the dates and the signatures.

The npm inventory combines the packages physically present and those of `server/bundled-packages.json` built into the server. The npm digests cover their manifests. The check makes sure that each notice is present in `server/THIRD-PARTY-NOTICES.txt`. The licenses folder holds a copy of it named `serveur-npm.txt`. The V8 cache is prepared on the bundled modules of the server. The verification entry point is `app/dist/workers/api.mjs`.

The V8 cache is only shared with versions built with the same Node. To check that it can be moved, copy the assembled tree to another folder, then run `node installer/warm.mjs "<copy>" "<new data>" verify`. The diagnostic uses Node's native trace to count the entries really accepted, then starts the host. See [the Node documentation](https://nodejs.org/api/module.html#moduleenablecompilecacheoptions).

## State of the installation

- The target of the program is `{autopf}\Immich Windows Edition` in user mode and that of the data is `%LOCALAPPDATA%\Immich Windows Edition`. `/DATA=...` and `/DIR=...` are for the first installation. An update keeps the existing paths.
- The first window asks for the language. Inno Setup reads its texts before running any code: choosing the other one opens the same installer again with `/LANG`, which skips this window. `Exec` refuses to do it, hence the direct call to `CreateProcessW`. Without interaction there is no question: the wizard keeps the language recorded by the last installation, and the program keeps its own.
- A single page then asks for both folders, the start with Windows and the desktop shortcut. Its title says whether this is an installation, an update or a repair. The boxes are ours: `/TASKS=startup,desktopicon` still works, read by the code.
- Up to 4.0.1.6, the folders, the settings file, the marker and the uninstall key carried the first name of the project, "Vitrine", or an identifier made from it. A new version renames them. Once the program is closed, `adopt` in `setup.mjs` first renames the program folder there and back, which shows that nothing holds it, then renames the data folder, writes its new path in the manifest, replaces the marker, then renames the program folder: the installation works at each step, and a wizard cut in between goes on from there. If a file of these folders is open elsewhere, nothing is renamed, the wizard says so, and the program opens again. The old key is removed once the new one is in place. A folder chosen by the user under another name keeps it. A library kept in `%LOCALAPPDATA%\Vitrine` after an uninstallation is offered by default. Inside the data folder, the host renames its own files at the next start (`former.rs`), and puts the old names back if it has to return to the previous version.
- On an existing installation, the "Start with Windows" and "Create a desktop shortcut" boxes start from the actual state, not from what was ticked the first time. A startup entry disabled in Task Manager is unticked there. Without interaction, startup stays as it is and the shortcut is only updated if it exists.
- The wizard checks the paths of the data and the program, the launcher, the manifest and the destination folders before copying. It refuses junctions, even when their target is gone. The preliminary check covers the version about to be written. `test-paths.mjs`, run by `test.ps1`, checks these refusals in a temporary NTFS folder. Another process of the same account could still change a path after the check.
- The program receives `quit --data ...` before an update. An exit with an error blocks the installation. The new versioned tree is placed beside the active version. The new launcher is renamed last, followed by the JSON manifest, written through a synchronized temporary file and then renamed. Only `pending` changes during an update. A repair keeps the manifest. A version already waiting or on trial is replaced by a newer one, never by an older one: once the program is closed, the host first cancels the trial under way, then takes the waiting version. The supervisor decides the outcome of the trial.
- With Inno Setup 7.1.1, a launcher started by a wizard without elevation inherits RedirectionGuard by default. This protection prevents PostgreSQL from following the private junctions created for accented paths. The `RedirectionGuard=no` directive concerns this wizard. The check of junctions in the install and uninstall paths stays in `setup.mjs`. The bench queries the policy of the process serving its command channel after each start, updates included. Review this choice whenever the compiler changes.
- The launch happens in `ssPostInstall`, after the launcher is renamed and the manifest published. Inno Setup runs the ordinary `[Run]` entries too early for this scheme. The bench checks the order of both events in the log, then the real HTTP answer.
- Uninstalling uses `quit` and `cleanup` before the files are removed. The data is kept in silent mode. For interactive deletion, two confirmations, the path, the size and the ownership mark are required. A junction or an unidentified existing folder prevents the deletion. A library is recognized by `db\PG_VERSION`. The settings file only exists after a first change. If the program is installed again in another folder, the mark follows it, provided that the drive of the old one answers and no longer has a manifest.
- An interrupted first copy can be resumed. The copy places `setup\copying.txt` before everything else, so after the folders are checked, and `commit` removes it once the manifest is published. Without this mark, an existing `panel` or `guide` is refused. If the executable is missing, repair and uninstallation go on without asking it to quit.
- No Windows service is registered for the application.

## Release

Each published version carries four files: the installer, `latest.json`, `latest.json.sig` and `sources-tierces.tar`.

1. **Our sources.** The public repository and the archive shipped with the program contain the host, the panel, the Immich patches and the build recipes. The website offers this archive to all its visitors, as required by section 13 of [the AGPL](https://github.com/immich-app/immich/blob/v4.0.1/LICENSE).
2. **The sources of others.** [third-party.json](third-party.json) lists the GPL, LGPL, MPL and AGPL components shipped, with the address, size and digest of their exact sources. `third-party.mjs collect` downloads them, `pack` checks and gathers them. [SOURCES.md](../SOURCES.md) comes from the same tool. The MSYS2 packages come with their PKGBUILD and patches; the version comes from the local MSYS2 database, the one that provided the DLLs.
3. **When a component changes**: compare `inventaire.json` with the list, correct the list, then run `collect` again. A known archive whose digest changes stops the tool. Git must be in the PATH: one of the sources can only be downloaded with it. When jellyfin-ffmpeg changes, also run `ffmpeg-notices.mjs` again, which gathers the notices of the linked libraries in `licences/ffmpeg-tiers.txt`.
4. **What is not shipped**: the recognition models, which Immich downloads on demand and whose face model is reserved for non-commercial research; the Microsoft DLLs, except those that Python, NumPy and .NET distribute themselves. Recognition therefore needs Visual C++ (x64): if it is missing, the home page of the panel offers to download it.
5. **FUTO Backups is removed** by [patch 31](../server/patches/31-no-futo-backups.patch). Its license, Source First 1.1, restricted the distribution of the whole. With each new version of Immich, check that it does not come back through another dependency.
6. **The name and the logo** belong to the Immich project. This program never presents itself as official.

## Validating a version

After the assembly, copy the complete folder on NTFS under a path containing spaces and accents. With the build Node, run for example `node installer/warm.mjs "C:\work\Été test" C:\work\check verify`. The command requires a data folder that does not exist, reads the accepted and rejected V8 cache entries in Node's diagnostics, then starts the copy to check the stack. The acceptance of the cache and the success of the start are two separate checks.

The installation bench first makes sure that the trial profile is absent, under both its names, from the Start menu, the automatic startup and the uninstall registrations. Its screenshot modes, light, dark and English, use a private desktop with a specific version of the test wizard. That one places the files and the manifest under the work folder, without any registry entry or shortcut and without starting the server. The `/DStyle=light` and `/DStyle=dark` parameters are reserved for the screenshot builds. The product keeps the dynamic theme. Allow enough space for both copies and the test executables, or ask for `-SkipCaptures` if the pages have already been checked.

The digest of the host must match the exact binary chosen. After any change to the launcher or the server scripts, freeze and warm up again. The installable version requires a host that supports `quit --data` and `cleanup --data`. Do not redistribute a package that has not been validated.

### Self-contained panel

With `-Panel`, the assembler requires ImmichWindowsEditionPanel.exe and its dependency file. It looks for the two win-x64 runtime packages in the folder given by `-Nuget`, C:\iwe\nuget by default. The versions come from ImmichWindowsEditionPanel.deps.json. The freeze includes the SHA-256 of the NuGet packages of .NET and Windows Desktop as well as the license texts and notices that come with them. The inventory holds the digest of the published files of the panel separately.

## Preparing an update

`publish.mjs` only writes to a trusted local NTFS folder. It talks to no service. Use the build Node, outside the output folder. Keep the key, the output, the repository and the notes apart. Never put a key in the published folder.

Create the key **only once**, on the signing computer, and keep a protected private backup. The only standard output of this command is the SPKI public key in base64, to be built into the panel beforehand.

```powershell
node installer/publish.mjs --new-key C:\secrets\publisher.pem
```

The PKCS#8 PEM file is created under a Windows ACL reserved for the user, and can never be overwritten. A replacement key would require updating the panels that trust the old one. The next command reads the path of the key from the environment of this session. The notes are a short UTF-8 text limited to 8 KiB. Only run it on the final, checked installer, after any Authenticode signature.

```powershell
$env:IWE_KEY = 'C:\secrets\publisher.pem'
node installer/publish.mjs C:\delivery\Immich-Windows-Edition-4.0.1.1-x64.exe C:\release C:\delivery\notes.txt
Remove-Item Env:\IWE_KEY
```

The publisher copies the EXE to a temporary folder on the target volume, measures its size and SHA-256, then signs the exact UTF-8 bytes of `latest.json`, final line feed included. The ECDSA P-256 signature with SHA-256 is stored in `latest.json.sig` as 64 IEEE P1363 bytes. A version number already present cannot be used again for another image. The `.iwe-publication` lock prevents two publishers from working at the same time.

The EXE becomes available first, followed by the signature and the manifest. Each name appears atomically. The last two files are replaced separately. In between, or after an interruption, the panel may refuse the pair. Run the same publication again in that case, after checking that no publisher is running if an orphan lock has to be removed. To serve the result, keep these three files together and unchanged, in particular without converting line endings. The signature of the manifest replaces neither Authenticode nor the redistribution obligations.

`node installer/test-publish.mjs C:\work C:\delivery\test-installer.exe` creates a throwaway key, then removes the temporary files. It checks the public key, the signature, the bytes of the EXE, the refusal to overwrite a key and the refusal to use a version again with different bytes.

An update from the panel runs `/SILENT /SP- /NORESTART`. The wizard reuses the language and the path already recorded. For an existing program, this mode keeps the actual startup setting, even if it was changed in the panel. The bench uses a private desktop to check the messages refusing an older version. The `/VERYSILENT /SUPPRESSMSGBOXES` options are reserved for tests without interaction.

## Archive of the Windows edition

To build the version meant for installation, start from the exact build commit and pass its full SHA with `-SourceCommit`. Without this parameter, the final build takes the current HEAD before the assembly and checks it again before and after archiving. Freezing the binaries, `-StageOnly` and `-TrialBuild` do not add the archive automatically. To prepare a complete folder before the Inno compilation, combine `-StageOnly` and `-SourceCommit`. The path of the build Git is set with `-Git`.

`sources.mjs` checks the revision, the absence of changes and untracked files within the scope, the file types and several signatures of private data. It uses `git archive --format=zip` for the `server`, `ml`, `host`, `panel`, `installer`, `tests/host` and `docs/guide` folders only. The other working documents stay private. A virtual `README.txt` file gives the build revision and the [Immich v4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a) tag. The script checks the revision comment of the archive and compares both copies once written to `licences` and `versions/<version>/build/www`. The archive is created after the inputs are checked, so that the SHA of the commit does not depend on a file containing that SHA.

When the archive is present, the warm-up downloads it without a session on the local port and compares every byte with both copies. It then opens a test account in the temporary data and checks the link in `/api/server/about`. The data of this instance must not be kept in the package. This check does not guarantee that guests of an album can see the link.

The automated check is not enough to authorize a release. Before going online, read the content actually extracted, confirm that the executables come from the announced commit, check the complete offer of sources and really download `/immich-windows-edition-sources.zip` without a session. The archive contains the adaptations and the build recipes. It contains neither the full Immich tree nor the sources of all the dependencies. The redistribution checks described above are still required.

## Panel and user guide

When a panel comes with the new version, the wizard checks the old folder and refuses a link, a junction or an existing folder without an installation manifest. It closes the panel of this installation, recognized by its path, then asks the program to close with `ImmichWindowsEdition.exe quit` before removing the old `panel` folder. The order matters: up to 4.0.1.4, an open window could hold back the server, which no longer heard `quit`. This way, DLLs removed from the new runtime do not stay behind. An interruption after this deletion may require repairing the interface. The version trees of the server stay separate.

`assemble.mjs` includes the guide as soon as its index is present or the panel is requested. The whole is pinned in `versions.json`. `guide.mjs` limits the list to the two pages, in French and English, their style and their sixteen screenshots. Only keep illustrations made with demonstration data, and check them by eye. The guide of the installation is copied to `{app}\guide` and replaced under the same rules as the panel. The source check also applies this list to the content of the public archive.
