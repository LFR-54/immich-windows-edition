# Journeys in Edge

The bench opens Microsoft Edge without a window, with a new profile under the work folder. The DevTools connection uses Node's WebSocket. The server settings are written before it starts and the ports are chosen on the loopback interface. It needs an assembled program, Node 26, the Immich test corpus, a test HEVC video and a new folder on NTFS.

```powershell
node .\tests\web\journey.mjs C:\work\Program C:\work\web-1 C:\corpus\test-assets C:\corpus\4k-hevc.mp4
```

The usual mode uses a local external library with copies of the six files. The bench turns off persistent conversion and turns on on-demand streaming in its own instance. The path of `msedge.exe` can be given as the last argument. These scripts install no driver.

For the remote profile, give the absolute path of Python 3 in `VITRINE_TEST_PYTHON` and add `--remote`. The bench assigns the free letter `R:` to the temporary subfolder `subst-vitrine` once the roles are running, and releases it at the end. It refuses to replace an existing letter. It uses a real local folder to test the decisions of the server, without reproducing the caches or delays of a provider.

The bench creates the account, signs in and uploads a JPEG from the page. It waits for the thumbnails in the timeline, checks the size of the images in the viewer, searches by name, opens the map and checks the answer of the markers. The traffic of the pages is limited to the loopback interface. The remote map style is therefore blocked and its request is recorded. The presence of the canvas and the success of the API do not prove that the base map is drawn.

For video, the check covers the player element, the position, the decoded size, the HTTP answers and the quality chosen. The H.264 test makes sure that there is no HLS manifest. The HEVC test accepts native playback if the browser supports it. Locally, the complete analysis of the packets provides an index and the player can use HLS. The album and the link are created through the API. They are opened and played in a separate context, without the owner's cookies.

The results are in `report.json` and in the PNG screenshots. Look at the cancelled requests, the deliberate blocks and the console errors, even if the program returns 0. The report removes the URL parameters and the sharing key from the paths. The browser profile, the databases and the logs contain sensitive test data. Keep them out of the repository.

## The setup guide

[guide.mjs](guide.mjs) follows the setup of a server in Edge, in French: accounts, external library, shared album, protected and then removed link, restore. It then copies the photos and builds a second installation from that copy. Run it again after any change to the pages of Immich. The last argument, optional, receives three images. The bench creates `C:\Photos` and erases it; it refuses to start if this folder exists.

```powershell
node .\tests\web\guide.mjs C:\work\Program C:\work\guide-1 C:\corpus\test-assets docs\images
```

## Measuring FFmpeg on its own

On Windows x64, with Python 3.14 and `ffprobe.exe` next to `ffmpeg.exe`, run it in a job limited to the desired load.

```powershell
python -I -B .\tests\web\measure-video.py C:\work\ffmpeg\ffmpeg.exe C:\corpus\4k-hevc.mp4 C:\work\measure-1
```

The program records the peak of private committed memory of each FFmpeg and the maximum of its resident set, then compares the digests of the same uncompressed 720p images. The gap between packets received and images produced indicates the work in flight. The number of surfaces allocated by the decoder cannot be deduced from this value alone.

## Eleven camera files

This journey requires authorized originals on NTFS, a working copy of the program, Python for Windows x64 and a new folder on C:. No private file is part of the repository. The corpus contains one DNG, four JPEG, three RW2 and three MOV files. The sorted list must follow the order of `private-corpus.py`. The first video is also used for the on-the-fly streaming test. Do not replace the corpus of eleven items with a full photo folder.

```powershell
$env:VITRINE_TEST_PYTHON = 'C:\tools\python.exe'
& $env:VITRINE_TEST_PYTHON -I -B .\tests\web\private-corpus.py copy A:\authorized-corpus C:\test\copies
node .\tests\web\media.mjs C:\test\Program C:\test\journey C:\test\copies\Photos
& $env:VITRINE_TEST_PYTHON -I -B .\tests\web\private-corpus.py check A:\authorized-corpus C:\test\copies
```

The parent folder `C:\test` must already exist. The first script refuses reparse points in the paths of the corpus, gives neutral names to the copies and checks their SHA-256. Run the last check even if Edge or the program stops with an error. After looking at the images and checking the result, delete the test folders, including the Edge profiles, the database, the logs, the screenshots, the converted files, the copies and their digests. The bench never deletes a folder by itself. If the bench was killed abruptly, check the temporary letter and only call `server/tools/subst-test.py detach` with the `subst-vitrine` folder of this test.

The bench creates an account through the API before signing in on the Immich page. It keeps the conversion settings of the version shipped. The map and reverse geocoding are off for these tests. The upload button opens the Edge file picker for each copy. Both the answer of the server and the appearance in the library are required. A second series is created through the external library API with the same local copies. Finally, the first video is copied to the temporary drive described above.

Two separate Edge profiles are used to test the owner and a guest. The browser limits name resolution and sends any traffic outside the loopback interface to a refusing proxy without a relay. The bench watches the URLs without intercepting the large upload bodies. It checks the archive really downloaded by the button of the page, its table of entries, the CRCs and the presence of the readme file. It opens the owner's help from the account menu, then downloads the sources. On the guest side, it uses the buttons of the album, the password form, the unlocked album and the individual share. Each button must start a native download, without router navigation or any new console error. Each archive is compared with the one in the installation.

The metrics in `measurements.json` cover the test folder. Keep this file locally until it has been examined.

- `measure-conversions.py` finds the MP4 files created by FFmpeg in `encoded-video`. The measurements run from the first detection of the process to its disappearance. The final check also requires Immich to confirm the success, and measures the file produced.
- `peakMiB` is the highest peak of private committed memory reported for FFmpeg. `stackMiB` is the largest instantaneous sum of the private bytes of the host and its descendants. These measurements exclude Edge. The processor time counters are divided by the elapsed time and the number of logical processors. `groupPercent` covers the processing role and its children, `ffmpegPercent` the conversion alone. The target period is 250 ms. A process that starts and stops between two readings can escape the measurement.
- Player measurements begin once playback is under way. `boot` includes the navigation. Compare `advance` and `seconds`, then look at the waiting events, the lost frames and the seeks. `stallMs` estimates stalls by sampling and can miss short interruptions. For HLS, check the segments, the quality level and the switch to playback priority. A test with a local folder under `R:` measures neither the network nor the cache of a provider.
- The network capture covers the tabs being driven. A 401 answer from the sharing API and its network diagnostic are expected when the protected form opens. The bench also requires the password to give access to the album. Examine each cancellation, especially those related to page changes, ranged video requests and downloads handled by Edge. An HTTP answer and a moving position are not enough to judge the quality of the image. Look at the screenshots of the media alone on the test computer.

## Publishing videos and retries

These two exercises use the copies of the previous journey and the same Python interpreter. Each run creates its own data. Never give an existing data path. The photographs, videos, server logs and altered copies stay private and must be erased once the digests have been checked.

```powershell
node .\tests\web\resources.mjs C:\test\Program C:\test\normal C:\test\copies\Photos normal
node .\tests\web\resources.mjs C:\test\Program C:\test\pressure C:\test\copies\Photos pressure 390
```

- The first exercise uses the original settings. It measures the three conversions of a library of eleven items and alters 768 KiB in the middle of an extra copy of the first video. It checks that this copy still gives at least 300 images. For the second video, `range.py` reads the beginning of an HTTP 206 answer through a small TCP window. It checks that the file is really open, holds the connection, refuses delete sharing with a second Windows handle until three seconds after FFmpeg is gone, then finishes the HTTP read. The old content must match by SHA-256 and the new file must have another NTFS identity. The bench changes the target resolution so that the versions differ. It compares the content answered to a request carrying the old ETag in `If-Range` with the complete new file.
- For the second exercise, place **the whole bench**, Node and all its children, in a Windows x64 job limited to 1,930 MiB of committed memory. This is a deliberate constraint of the bench. `pressure.py` refuses to reserve memory if this limit is missing. The command first prepares a complete version of the ProRes file, then temporarily reserves the number of MiB given as the last argument. Adapt this amount to the idle cost of the instance if needed. The test fails if the first encoding is incomplete, if the shortage does not occur or if it prevents the server from answering. Wait for both real delays of two minutes. The job must appear among the failures of the queue after the third attempt. The initial MP4 must keep its digest and its 312 images. The bench then frees the memory and asks for the conversion again.
