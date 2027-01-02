# The panel: `panel\ImmichWindowsEditionPanel.exe`

WPF on .NET 10, the Fluent theme of Windows 11, light or dark to match the system, rounded shapes and the colors of Immich. No third-party package. The icon opens it on demand; once closed, it no longer runs.

It only knows [the channel of the host](../host/README.md#the-channel): everything it shows comes from there, everything it changes goes through it. A failure of the panel therefore never affects the server.

## Building and checking

```powershell
$env:NUGET_PACKAGES = 'C:\iwe\nuget'
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
$env:DOTNET_CLI_HOME = 'C:\iwe\claude\dotnet-home'
$env:DOTNET_GENERATE_ASPNET_CERTIFICATE = 'false'
$dotnet = 'C:\iwe\tools\dotnet\dotnet.exe'
& $dotnet build panel --artifacts-path C:\iwe\build\dotnet
& $dotnet run --project tests\panel --artifacts-path C:\iwe\build\dotnet -- C:\iwe\build\captures
& $dotnet publish panel -c Release --artifacts-path C:\iwe\build\dotnet
```

Without `DOTNET_GENERATE_ASPNET_CERTIFICATE`, the first run of .NET adds a "localhost" development certificate to the Windows account.

A warning is an error. The published version contains its own .NET: the user has nothing to install.

The bench in `tests/panel` opens the real window off screen, facing a fake host. It clicks through every page, compares the commands sent with those expected, checks font sizes and bindings, measures the gaps between cards, looks for texts left in the other language, truncated numbers, buttons without a label and anything clickable that does not show the hand cursor, and saves each page. Followed by `clair`, `sombre`, `light` or `dark`, it keeps to one theme and one language, French for the first two and English for the others: run together, all four finish in under a minute. The chart of resources shows `tests/panel/measures.json`, ten minutes recorded on a real installation by `tests/host/record.mjs`. **Look at the images**: a green bench says nothing about a cut text or a bad alignment. With `--instance` and `--data`, it visits a real installation without changing anything in it.

## Where to find what

| File | Role |
|---|---|
| `Program.cs`, `Place.cs` | One panel per installation; which host, which data |
| `MainWindow.xaml` | Menu, title, announcements, questions on top of the window |
| `PageBase.cs` | What the pages share: saving, confirming, asking for a secret, reporting a refusal |
| `Pages/` | One page per menu entry |
| `Host.cs`, `Session.cs` | The channel; the status read every two seconds and the commands |
| `Status.cs`, `Settings.cs` | The same names as `host/src/status.rs` and `host/src/settings.rs` |
| `Feed.cs` | Finding, downloading and checking a signed update. `--latest` writes its number without opening a window, for the host |
| `Controls/`, `Styles.xaml` | Setting row and group, tile, chart, steps of the start and of the stop, banner, question; the logo, every color and measure |
| `Format.cs` | Sizes, dates, plurals, sentences |
| `Speech.cs` | French or English |
| `Releases.cs` | Release notes of this edition and of Immich, in both languages, and the order of the versions |

## House rules

- **The page keeps nothing.** After a command, it shows what the host answers, including when it refuses. A setting changed elsewhere, by a restore, shows too: the host counts the changes in `settingsChanges`. One exception, the text being typed: `controls:Field` keeps it until "Save" or until the page is left.
- **A late answer does not count.** Anything waiting for the network is cancelled with `Dialog.Stopped` or carries a number, like the search for updates. "Cancel" only stays active during a job if that job can really be interrupted (`Stoppable`).
- **Nothing starts behind the user's back.** An installer received while another page is open waits for a click.
- **A new setting**: the field in `settings.rs`, the same one in `Settings.cs`, a `controls:Setting` row in the page, a check in `tests/panel/Captures.cs`.
- **Theme colors only**, through `DynamicResource`. A hard-coded color breaks dark mode or high contrast. Immich's blue is no exception: `Styles.xaml` replaces the seven accent shades of Windows (`SystemColors.AccentColor…`), and the whole theme follows. Only the five petal colors, behind a white icon, are fixed.
- **Rounding**: pill-shaped buttons, cards at 18, questions at 26. Setting rows that follow one another go in a `controls:Group`, which adjusts their corners and gaps.
- **Spacing**: a page is a `controls:Flow`. 12 points between two cards, 28 above a subtitle, 4 inside a group. No manual margin between two cards: the bench refuses it.
- **Margin**: the main block is 10 points away from the top, the right and the bottom. The bench measures it in each screenshot.
- **Cursor**: `App.xaml.cs` gives the hand to all buttons, menus and lists at once. A new clickable element that is not a button asks for it with `Cursor="Hand"`.
- **Texts**: short and factual, in both languages where they are used, `{local:Say 'Ouvrir', 'Open'}` or `Say("Ouvrir", "Open")`. No explanatory sentence: that is what the user guide is for.
- **Screen readers**: a "Change…" button also carries the label of its row, which `Setting` does by itself. A button is not destroyed by its own click, otherwise the keyboard loses its place. Listen to a checkbox or a toggle button through `Checked` and `Unchecked`: a screen reader switches it without sending a click.
- **A new version** starts with its notes, at the top of `Releases.cs`. The bench refuses a first entry that is not the version in `installer/release.txt`. When Immich itself changes, its notes go in its own list, in our words and with the link to the official page.
- **A destructive question** says what will be lost, and its button carries the verb, never "OK".
- **WPF traps already met**: the language is changed after the theme is loaded, otherwise some texts silently stay at 12 points (`App.xaml.cs`); `_` in a button text becomes a shortcut; a failed binding only appears in the trace, which the bench reads; a menu inherits the font of its button, so an icon font goes on the icon alone, otherwise the menu only shows squares.
