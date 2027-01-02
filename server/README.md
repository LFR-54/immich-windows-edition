# Windows layer of the Immich 4.0.1 server

## Building

`tools/check-encoding.mjs` examines the patches before they are applied and the text files of the rebuilt website before assembly. It checks strict UTF-8, reports suspicious encoding sequences and compares the decompressed gzip and Brotli copies with the file shipped. Legitimate occurrences of the words "Âge" and "VERSÃO" are kept in the translations.

In a new PowerShell process, from this folder. The short work folder and both output subfolders must not exist.

```powershell
powershell.exe -NoProfile -File .\build.ps1 -Work C:\iwe\astra\s-new -Output C:\iwe\astra\version
powershell.exe -NoProfile -File .\test.ps1 -Work C:\iwe\astra\s-new -Mode Windows
```

- The default values of [build.ps1](build.ps1) match the local artifacts of the study phase. Provide the unmodified GitHub tree [4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a), Node 26.15.1 x64 and portable Git under `Tools`, and pnpm 12.26.0 under `Cache\pnpm\pnpm-native.exe`. `Cache\st` and `Cache\cache` hold the packages and metadata. The build is offline by default. `-Online` lets pnpm complete the cache according to the lockfile; it is needed when a patch changes `pnpm-lock.yaml`, because pnpm then checks the age and origin of the packages online.
- `Modules` provides the local `native` and `walkrs` outputs, DLLs included. `Resources` provides the geographic files and the WASM plugin listed in [resources.json](tools/resources.json), which gives their digests. The script checks the entries of the tag, the Node and pnpm tools and the resources, then each patch. Both modules are built with [native/build.ps1](native/build.ps1) and [walkrs/build.ps1](walkrs/build.ps1).
- `server` and `build` move together. The first already contains both native modules and the production dependencies. `test.ps1` offers `Upstream`, `Paths` with adapted TypeScript imports and Unix test tools, and `Windows` with two more test files adjusted for drive letters. The original tests are restored at the end of the run. Keep the JSON reports out of any distribution: their diagnostics may contain the test environment.

### FUTO Backups

Immich 4.0.1 contains a backup module, FUTO Backups. It needs restic, which is not part of this edition, and its license, Source First 1.1, reserves its distribution for non-commercial use. [Patch 31](patches/31-no-futo-backups.patch) removes it from the server, the website and `pnpm-lock.yaml`, along with the dependencies that only it required. Immich's own database backups remain.

### Bundling the server

After compilation, [bundle.mjs](tools/bundle.mjs) works on the private production installation with esbuild 0.28.2, as locked by Immich. The Vitest tests cover the separate sources. The delivery contains shared ESM modules, without name minification. Nest classes, logs and class references keep their names. The Windows redirections are chosen according to the importing file. For `fluent-ffmpeg`, only the processor that runs the conversions receives our process adapter. The [preload](windows/preload.mjs) still provides the original paths used to find the data and the embedded mode. It no longer installs a resolution hook.

The [list of reviewed modules](tools/bundle-locations.json) pins the digests of the files that use their own location and of the migration provider. During an update, review each change, in particular file system access, dynamic imports and data folders. Bundling fails on a new dependency that cannot be found outside the known optional ones, on an unexpected location or on a modified migration provider. Kysely keeps its own check of the migration modules. Reading the folder and the imports go through a generated table.

[pack.mjs](tools/pack.mjs) keeps the binaries and their declared dependencies, as well as the data of Socket.IO, gRPC and the FFmpeg presets. Build tools, source maps and Prettier stay out of the delivery. The HTML and text templates really use ReactDOM and both versions of Tailwind. The paths of the Fig command line and the optional `pretty` formatting are excluded. [The checks after assembly](tools/optional-smoke.mjs) exercise the rendering of these emails without sending any, an OAuth discovery on the loopback interface, and the Swagger resources.

[The notices](tools/bundle-notices.mjs) associate the bundled modules with their license files, the mentions in the code and the notices found in the READMEs. The additions in [licenses](tools/licenses) give their source URL. For `@oazapfts/runtime` and `truncate-utf8-bytes`, the packages name the license without shipping its text. The notices include the matching standard SPDX text and state its origin. Bundled modules must be reviewed again before any redistribution.

### Rebuilding the native core for Windows

Run [native/build.ps1](native/build.ps1) in a new PowerShell. The script works on a copy of `native/` from the official tag. It requires a new output folder and the Cargo cache of the lockfile in offline mode. `-Online` allows missing downloads under the lockfile. It needs MinGit, MSYS2 CLANG64, Rust GNU, LLVM, pkg-config and libvips 8.19 with its HEIF and JXL modules, all for x64 UCRT. `-Target` reuses a trusted Cargo cache. Keep the same MSYS2 environment as for the validated package.

```powershell
powershell.exe -NoProfile -File .\native\build.ps1 -Work C:\iwe\astra\rust-new -Output C:\iwe\astra\modules\native
```

### Rebuilding walkrs

[walkrs](https://github.com/immich-app/walkrs) 0.0.17 walks through the folders of the libraries. [The patch](walkrs/windows-paths.patch) accepts drive letters and network shares, and returns the paths with forward slashes. [Cargo.lock](walkrs/Cargo.lock) pins its dependencies, which the original project does not lock. The recipe runs its tests before delivering the module.

```powershell
powershell.exe -NoProfile -File .\walkrs\build.ps1 -Source C:\iwe\src\walkrs -Work C:\iwe\astra\walkrs-new -Output C:\iwe\astra\modules\walkrs
```

Place `walkrs` next to the new `native` and pass `-Modules C:\iwe\astra\modules` to the build script of the server. The native script resolves the CLANG64 DLLs from the PE imports. The empty import file for napi-build stays in the work folder. The module resolves the Node symbols dynamically.

## Preparing the private cluster

PostgreSQL 19, UTF-8, ICU `und`, SCRAM authentication, loopback interface and private port. Install the pgvector extension files into this PostgreSQL. On creation and at each version change, before any application starts, open the `postgres` database with its administrator, pass `IWE_DATABASE_PASSWORD` to the psql process alone and run `psql.exe -X -v ON_ERROR_STOP=1 -f <version>\server\bootstrap.sql`. The [SQL](bootstrap.sql) can be run again and renews the secret of the role. Do not turn on query echo. The server requires the dedicated owner, not a superuser. Restoring replaces the objects of this role in this database. Never share this role with another service. Only accept trusted dumps made by this distribution.

## Running

From `<version>\server`, with a filtered environment and no inherited Node, PostgreSQL, Immich or Redis variables. Start PostgreSQL and Valkey, then the API. Wait for its `ready` event and start the second role only outside maintenance.

```text
node.exe --import ./windows/preload.mjs ./windows/launch.mjs api
node.exe --import ./windows/preload.mjs ./windows/launch.mjs microservices
```

| Variables required by both roles | Value |
|---|---|
| `IMMICH_PORT` | Port of the API, from 1 to 65535 |
| `IMMICH_MEDIA_LOCATION` | Absolute persistent folder on a local drive, in the form `C:/…` |
| `DB_USERNAME`, `DB_DATABASE_NAME`, `DB_PASSWORD`, `DB_PORT` | `immich`, `immich`, secret of the role and local port |
| `REDIS_PASSWORD`, `REDIS_PORT` | Valkey secret and local port, noeviction policy |
| `PG_BIN` | Absolute folder containing pg_dump.exe and psql.exe |
| `FFMPEG_PATH`, `FFPROBE_PATH` | Absolute paths of the two private executables |
| `SystemRoot`, `TEMP`, `TMP`, `PATH` | Keep the Windows context of the account and limit the path to the folders of Node, FFmpeg and Windows |

| Optional variables | Behavior |
|---|---|
| `IMMICH_HOST`, `IMMICH_TRUSTED_PROXIES` | API on 127.0.0.1 by default, proxy 127.0.0.1. Stay local until the administrator is created. |
| `IWE_NEAR` | Given by the host to the API role, including during maintenance. List of IPv4 subnets separated by commas, among `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` and `100.64.0.0/10`. Also allows the exact source `127.0.0.1`. An empty, invalid or duplicate value stops the launch. If absent, no filtering is added. |
| `IMMICH_ALLOW_SETUP` | `true` only on the first local start |
| `IMMICH_BUILD_DATA` | The sibling `build` folder by default |
| `IMMICH_CONFIG_FILE` | Absolute path. Leave it out to keep every setting manageable. |
| `IWE_LOCAL_DRIVES` | Distinct physical letters in upper case, without spaces or separators, for example `AC`. Same value for both roles. If absent, no remote profile. If empty or malformed, the launch is refused. |
| `IWE_ML` | `1` allows the AI according to the Immich setting, on by default. Other values lock it to false without changing the choice in the database. On the first start, or on a configuration change that turns on a function, the worker queues the matching missing jobs and records it in `system_metadata`. |
| `IMMICH_MACHINE_LEARNING_URL` | Required if `IWE_ML=1`. HTTP URL of the relay on `127.0.0.1` with an explicit port. The launcher turns it into the `IMMICH_CONFIG_MACHINE_LEARNING_URLS` array. |
| `IWE_PUBLIC_URL` | HTTP(S) origin for sharing, without credentials. Used when `server.externalDomain` is empty. A change of address in the panel takes effect when both roles restart. |
| `IWE_STORE`, `IWE_STORE_ID` | Folder of another drive that holds the library, in the form `X:/…`, and the identifier expected in its mark. If absent, everything is in `IMMICH_MEDIA_LOCATION`. |
| `IWE_RESERVE_MB` | An upload that would leave less free space than this on the data drive is refused with HTTP 507. If absent, no check. |
| `PGIDLE_TIMEOUT` | 10 seconds by default |
| `NODE_OPTIONS`, `VIPS_CONCURRENCY`, `UV_THREADPOOL_SIZE`, `OMP_NUM_THREADS`, `RAYON_NUM_THREADS` | Measured profile `--max-old-space-size=640 --v8-pool-size=2`, `1`, `2`, `1` and `2` |

The launcher forces production, pgvector, the local hosts of PostgreSQL, Valkey and the microservices, the role and `NO_COLOR=1`. Composite connection URLs and Redis sockets are refused. `IWE_EMBEDDED` is internal.

## Control

Keep stdin open. One UTF-8 JSON line per command: `{"op":"stop"}`, `{"op":"status"}`, `{"op":"pause","reason":"memory"}` or `{"op":"resume"}`. The local pause of the worker's 16 queues also suspends the FFmpeg processes outside HLS. Other jobs under way finish. HLS limits remain under Immich's control. Notifications, backup and background tasks stay open.

When a conversion outside HLS is still active three seconds after `stop`, the worker cuts these FFmpeg processes and exits without validating the job under way. BullMQ recovers abandoned jobs once their locks expire and the stall is detected. Keep Valkey and its AOF journal. Interrupted conversions start again from the beginning. Test the HLS separation with `node tools/test-children.mjs microservices`, `FFMPEG_PATH` and a test `TEMP`.

Read stdout and stderr continuously. Only the stdout lines starting with `@iwe ` carry JSON. Each event includes `event` and `role`. `ready` gives `port` and `maintenance`, `maintenance` gives `active:true` and `url`, `queues` gives `ready`, `paused`, `names` and, on the worker, the totals `active`, `waiting`, `prioritized`, `delayed`, `failed`; `suspend` and `resume` give the `pid`. Check the job membership and the FFmpeg image before acting on a PID.

The maintenance URL contains a token valid for four hours. The launcher publishes a new URL every three hours. Filter the whole line before logging. Keep it in memory only during maintenance, and check the origin `http://127.0.0.1:<port>` before opening it.

Stop microservices, API, Valkey and PostgreSQL in this order. EOF is equivalent to stop. Exit codes: 0 for a requested stop, 7 for an Immich restart, 75 for a worker set aside during maintenance, others for an error. The restore probe starts a temporary API on an ephemeral loopback port.

`opening` comes before the connections are opened. Until then, the role is loading its code and cannot read its commands. It has nothing to close yet and the host can end it without waiting. Afterwards, and until `ready`, `stop` interrupts the startup, except between taking and releasing the migration lock. Suspend the stop deadline on receiving `migration` with `active:true`, then restore it at `active:false`. The worker publishes `queues` if the counters have changed within five seconds, and on `status`. `waiting` already includes `prioritized`.

## Recovering the administrator account

Only the local supervisor should send this command, on the private standard input of the API running normally. Do not expose it on the network, in the arguments of a process, in an environment variable or in a log. Any component able to write to this input has administrator rights over the library.

- The input is a JSON line `{"op":"password","password":"<value typed>","disconnect":false}`. The JavaScript length of the string must be at least eight UTF-16 units, like the `newPassword` check of the Immich API. Only the boolean value `true` asks for every session of this administrator to be revoked.
- Success gives `@iwe {"event":"password","role":"api","email":"<account address>","login":true}`. `CliService.resetAdminPassword` chooses the account with the rule of the original command. If there are several, `UserRepository.getAdmin` imposes no order. Show the address returned and avoid logging it.
- When password login was turned off, the API calls `enablePasswordLogin()` and then reads the configuration again without the cache. `login:false` means that the password was changed and the option is still off, for example if `IMMICH_CONFIG_FILE` locks it. In that case, correct the configuration that imposes this value. `login:true` confirms that the option is active, without testing the password through another login.
- Failure gives a single code in `@iwe {"event":"password","role":"api","error":"invalid"}`. The codes are `invalid` for a missing, wrongly typed or too short value, `not-ready` during startup, maintenance or shutdown, `no-admin` without an administrator account, `failed` for any other error. Immich writes its changes one after the other. After `failed`, check the state before repeating the operation. The processing role ignores this command.
- Accepted commands use the same sequential queue as the libraries. Shutdown waits for the commands already accepted. The event never contains the password returned internally by the CLI service.

`tools/test-password.mjs` runs with the provided Node, from the assembled server folder. Only use a PostgreSQL cluster created for this test, an empty Valkey, private loopback ports, the usual API variables and a new media folder. `IWE_TEST_EMPTY_PASSWORD_DB=1` must be set explicitly. The bench creates a throwaway account and leaves its database in maintenance. It checks the sessions over HTTP, the locked login option and the outputs of the processes. No real credentials are needed.

## Libraries on mounted drives

In the Immich administration, create an external library and add the absolute path, for example `R:\Photos`. The Windows account running the program must see this drive. Its mount and cache are managed separately by the software the user has chosen, for example RaiDrive. The program does not receive the provider's credentials. Keep the same letters. If a letter is reassigned to another account with identical names, the letter and the path are not enough to recognize that an original has changed.

The host gives the list of physical drives to each process. A drive that appears after startup is therefore still covered by the remote profile. For validated remote roots, the API keeps the upper-case letter and the spelling already recorded when only the case changes. It avoids `realpath`, which could replace the path with a UNC name. Local folders keep the physical resolution.

An unreachable root or an incomplete walk interrupts the reconciliation of missing files for any external library. For a known remote root, a listing without any recognized media also interrupts this operation, even if other roots of the library are well filled. Deletion notices from the remote drive wait for a complete scan. A disconnection that hides only part of the files, without an error reported by the provider, cannot always be told apart from a real deletion. If a whole root has been emptied on purpose, remove it from the library. Temporary errors are deferred in BullMQ from 30 seconds on, with random variation and a growing delay, up to 32 attempts.

For a remote RAW file, the server first looks for an embedded preview. Failing that, the decoder develops the complete RAW. An image that cannot be read from a complete copy fails as a damaged media file. Read failures of the drive can be deferred.

For a remote MP4 or MOV, patch [15](patches/15-remote.patch) reads the headers and tables, skips the recognized `free` and `skip` filler and takes enough data to keep the first complete video frame. It relies on the `stco` or `co64` position tables and the `stsz` sizes. The offsets stay valid in the local copy, where the skipped ranges are zero. An index placed after the data is attached to the shortened `mdat`. The video extraction and decoding calls use this copy. Other formats use at most 2 MiB from the beginning of the file.

The limits per preparation are 24 MiB read from the video file, 512 headers and 32 MiB of local size. Video preparations are serialized and share 32 MiB of temporary files with the cached photos. Going over the budget can prevent the preview from being made. Read-ahead and the cache of the provider, native access to RAW files, viewing requested by the user and the persistent previews of Immich have their own costs.

Patch [20](patches/20-remote-hls.patch) handles up to 432,000 frames, including all-intra videos without an `stss` table (two hours at 60 frames/s). This limit concerns the number of frames, provided that the copy fits in both budgets. Fragmented or encrypted indexes, or those with complex edits, do not give a remote HLS index. The [copy and index tests](tools/remote-samples.mjs) run with each build.

Background video conversion and the extraction of videos from motion photos are skipped for remote files. On-demand HLS streaming is on by default for every installation of this edition, local videos included. Explicit values in the database, in a file or in the environment take priority. If the administrator turns it off, the choice is recorded. Videos without a usable index may need a player able to decode the original. For PNG previews made from a video, each step (decoding, filter and encoding) uses a single thread to limit the number of large images held at the same time. The HLS decoder has half of the available logical processors, rounded down, between one and four threads. Whether it runs in real time depends on the throughput of the drive, the available processor and the codec. On the test computer, a 5,776 × 3,056 ProRes HQ video exceeds real-time conversion with four threads.

Remote jobs that can be identified receive the BullMQ priority 100. Local uploads go ahead of the remote work waiting. Changes to dates, descriptions, ratings and tags stay in the database, without writing any XMP file. A permanent deletion in Immich leaves the remote original in place and adds a literal exclusion to the library. Delete this pattern in Immich and scan again to import the file once more. The new entry does not recover the old changes.

## A library on another drive

[Patch 32](patches/32-store.patch) lets the files of `IMMICH_MEDIA_LOCATION` live in `IWE_STORE`, at the same place. The host moves them there ([how](../host/README.md#the-library-on-another-drive)); the server only has to find them.

- **Paths never change.** The database always names the file in `IMMICH_MEDIA_LOCATION`. `locate` returns the local file if it exists, otherwise its remote copy. It is called at the few places where Immich opens a file: the storage repository, `sendFile`, the digests, the AI, the decoder, FFmpeg and ExifTool.
- **Only some files can be there**: `upload`, `library`, converted videos and large previews. The list is written twice, in `windows-store.ts` and in `host/src/store.rs`. Change both.
- **An absent drive is not an absent file.** `RemoteReadError` puts a job back in the queue and answers HTTP 503 to a browser, where a missing file gives 404. The mark `.immich-windows-edition-store.json` tells the two apart. It is also looked at before reading, erasing or renaming there: a letter can go to another drive, which has files of the same name. A look less than one minute old is enough to read, less than five seconds to erase.
- **Removing and renaming** apply to both copies. Without the drive, nothing is renamed and the removal comes back later.
- **The integrity check** of Immich does not fetch the library back: a file that has left was compared before leaving, and its presence is only checked on Sundays.
- **Reading an original that has left** follows the same restraint as an external library on a remote drive, described above.

The host and the server must agree on the folder: it is given at startup, and changing it restarts both roles.

## Playback and recovery after a restore

The web player first tries the usual authenticated playback, including for a shared link. A decoding error or the choice of automatic quality asks for HLS if the server offers it. This setting is global, local videos included. A conversion already available can be used directly. The background conversion policy stays independent. The mobile client is unchanged.

The worker publishes `@iwe {"event":"playback","role":"microservices","active":true,"sessions":1}` at the first HLS FFmpeg, then the number of active sessions at each change. Closing or abandoning the last one gives `active:false` with `sessions:0`. Once the client is gone, allow five to six minutes without activity. Pausing the indexing lets HLS continue, subject to its own playback regulation.

The API moves the references of the media root in one transaction before `ready`. The first valid value initializes `system_metadata`. No path on an external drive is remapped automatically.

After the private queue has been reset, send `{"op":"requeue-missing"}` once to the worker when it is ready. It reuses the Immich selectors with `force:false`. The answer `@iwe {"event":"requeued","role":"microservices","counts":{"AssetGenerateThumbnails":1},"total":1,"unresolvedMoves":0}` counts the submissions by job name. In case of an error, `error` is `busy`, `not-ready` or `queue-failed`. Do not repeat it on a queue that already has jobs. An existing `asset_file` row whose file is gone belongs to the separate integrity check. Moves without a usable target, or with the storage template off, are still reported in `unresolvedMoves`.

The player also detects an MP4 of which the browser can only play the sound. When playback becomes possible, a video width of zero starts adaptive streaming if it is allowed. The menu events are captured before media-chrome stops their propagation.

### Network check and stopping during the first start

The filter applies to **the address of the TCP peer**. A proxy listening on this computer looks local to the server. The publication, authentication and limits of the proxy must be configured separately. The filter gives no additional trust to HTTP headers. On Node 26.15.1, [the listen start event](https://nodejs.org/api/diagnostics_channel.html#event-tracingnetserverlistenasyncstart) makes it possible to set a [BlockList](https://nodejs.org/api/net.html#class-netblocklist) before connections are accepted. The check relies on the behavior of this exact version of Node. Run these tests again before changing the runtime.

- `node server/tools/test-near.mjs` checks source addresses, HTTP requests and WebSocket upgrades on the loopback interface, including the counter of connection events and an existing rule.
- `node server/tools/test-near-maintenance.mjs <program> <new data>` opens two real connections from each source to the API and to its replacement during maintenance. The throwaway folder is left in maintenance.
- `node server/tools/test-stop-startup.mjs <program> <new data>` asks for a stop at the very beginning of the import of the cities, then checks that the import of this version is fully resumed. During startup, the launcher lets Nest return the application in order to close the SQL connections. A limit of fifteen seconds outside migration bounds this wait. Patch 28 abandons an interrupted geographic import at the boundary of a batch and prevents an incomplete table from being marked as up to date.

### Interrupted conversion, publication and recovery

Patch 30 handles the case where FFmpeg ends with code 0 after losing part of the video for lack of resources. It reads the error stream of the previews and of each pass, including the lines older than the final buffer of the library. Paths and metadata are left out. An isolated packet decoding error is still tolerated. A lack of memory, a full disk or an input/output error prevents the publication. The fallback from hardware to software remains that of Immich. If the software processing also runs short, the BullMQ job starts again after two minutes, with at most three starts in total. A persistent failure appears in the queue. Once the resources are free, ask for a new conversion.

The work file next to it carries the `.mp4.partiel` suffix, with an MP4 container requested explicitly. Both passes share the same prefix for their logs. The logs, their `.mbtree` file and a failed result are cleaned up. An abrupt interruption can leave this neighbor, which will be reused by the next conversion. The integrity check filters media extensions in `StorageRepository.walk`. The publication tries a direct rename. If Windows refuses, it moves the version being read to `.mp4.ancien`, publishes the new file and asks for the old one to be deleted. A player that is already open keeps its old content. If the second rename fails, the old name is restored before trying again. These two renames are separate and an opening between them may find nothing. If the process stops at that moment, the next conversion puts the previous file back before resuming the work. Temporary refusals by Windows lead to twenty new attempts, 500 ms apart. A permission error when reading the source does not trigger this mechanism. After publication, a difference in duration greater than 5% produces a warning. This check does not prove the integrity of the content.

### Sharing by link in Immich 4.0.1

Copy the address of the album `/share/<key>` as given by Immich. In the tests, it returns HTTP 200 and clicking a thumbnail opens the media. Loading `/share/<key>/photos/<id>` directly, or adding a query such as `?q=1`, makes the server return the HTML page with HTTP 404. The browser was able to show the media, but a robot may refuse the page, and the preview tags of the share are missing. In `server/src/services/api.service.ts`, the upstream version treats the whole suffix of `request.url` as the key. This route is unchanged here.

A protected link first causes an HTTP 401 answer from `/api/shared-links/me`. The upstream client waits for `Password required` to show the form (`web/src/lib/utils/shared-links.ts`). Once the password has been accepted, check that the album is really visible.
