using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Shapes;
using WindowsEdition.Panel.Controls;
using Path = System.IO.Path;

namespace WindowsEdition.Panel.Pages;

/// <summary>Installed version, next version, and how to go from one to the other.</summary>
public sealed partial class UpdatesPage : PageBase
{
  /// Last published version, if it is more recent than this one.
  Release? release;

  /// Installer received and checked, which only has to be started.
  string? ready;

  /// Last search that came through.
  DateTime? searched;

  /// Installed version and place where to look for the next one. When either changes, everything has to be read again.
  (string Version, string Address)? shown;

  string? previous;

  /// Present during a download.
  CancellationTokenSource? transfer;

  /// End of the last installer started. Shared by all pages: changing language makes them again, without stopping it.
  static Task installing = Task.CompletedTask;

  /// Number of the last search: the answer to another one comes too late and no longer counts.
  int turn;

  bool searching;

  public UpdatesPage() => InitializeComponent();

  string Address => Feed.Choose(Session.Settings.Update.Feed);

  Feed Source => new(Address, Shell.Publisher);

  /// Where the installer is copied before being started.
  string Workshop => Path.Combine(Shell.Place.Folder("tmp"), "installateur");

  /// <summary>Each visit searches again, unless an installer is arriving or waiting.</summary>
  public override void Open()
  {
    base.Open();
    if (transfer is null && ready is null) shown = null;
  }

  /// <summary>Nobody will see the end of this download.</summary>
  public override void Leave() => transfer?.Cancel();

  public override void Show(Status status)
  {
    InstallButton.IsEnabled = transfer is null && installing.IsCompleted;
    if (shown == (status.Version, Address)) return;
    shown = (status.Version, Address);
    NotesRow.Note = $"Version {status.Version}";
    Do(ReadPrevious);
    // A download under way comes from another place, or was meant for another version.
    transfer?.Cancel();
    (transfer, release, ready, searched) = (null, null, null, null);
    Clean();
    if (Address.Length > 0) Search();
    else ShowNothing();
  }

  public override void Fill(Settings settings)
  {
    Daily.On = settings.Update.Check;
    DailyRow.Visibility = If(Address.Length > 0);
  }

  // ----- State -----

  void Set(string state, string? detail, string? light, string glyph = "")
  {
    (State.Text, Detail.Text, BadgeGlyph.Text) = (state, detail ?? "", glyph);
    Detail.Visibility = If(detail is not null);
    Badge.Visibility = If(light is not null);
    if (light is not null) BadgeColor.SetResourceReference(Shape.FillProperty, light);
    Searching.Visibility = If(searching);
    SearchButton.IsEnabled = !searching && transfer is null;
    SearchButton.Visibility = If(Address.Length > 0);
    InstallButton.Content = ready is null ? Say("Télécharger et installer", "Download and install") : Say("Installer", "Install");
    // Only one colored button: that of the update, when there is one.
    SearchButton.SetResourceReference(StyleProperty, release is null ? "LargePrimary" : "Large");
    Offer.Visibility = If(release is not null);
    PreviousRow.IsEnabled = transfer is null;
  }

  /// <summary>Program built without an address: there is nothing to look for.</summary>
  void ShowNothing()
  {
    // A search may still be on its way.
    (turn, searching) = (turn + 1, false);
    Set($"Immich {shown?.Version}", null, null);
  }

  string? LastSearch => searched is { } date
    ? Say($"Dernière vérification : {Format.Date(date)}", $"Last checked: {Format.Date(date)}")
    : null;

  void Search(object sender, RoutedEventArgs e) => Search();

  async void Search()
  {
    var mine = ++turn;
    (searching, release, ready) = (true, null, null);
    Set(Say("Recherche de mises à jour…", "Checking for updates…"), LastSearch, null);
    try
    {
      var latest = await Source.Read();
      if (mine != turn) return;
      (searching, searched) = (false, DateTime.Now);
      if (Session.Status is { } status && latest.IsNewerThan(status.Version)) release = latest;
      if (release is null) Set(Say("Vous êtes à jour", "You're up to date"), LastSearch, "SystemFillColorSuccessBrush", "\uE73E");
      else ShowOffer();
    }
    catch (Exception error)
    {
      if (mine != turn) return;
      searching = false;
      Set(Say("Recherche impossible", "Couldn't check for updates"), Format.Sentence(error.Message), "SystemFillColorCriticalBrush", "\uE711");
    }
  }

  void ShowOffer()
  {
    if (release is null) return;
    Found.Header = $"Immich {release.Version}";
    var size = ready is null ? Format.Size(release.Size) : Say($"{Format.Size(release.Size)}, téléchargée", $"{Format.Size(release.Size)}, downloaded");
    Found.Note = release.Notes.Length > 0 ? $"{size}\n{release.Notes}" : size;
    Transfer.Visibility = CancelButton.Visibility = If(transfer is not null);
    InstallButton.Visibility = If(transfer is null);
    Set(Say("Une mise à jour est disponible", "An update is available"), LastSearch, "SystemFillColorAttentionBrush", "\uE896");
  }

  // ----- Installation -----

  void Install(object sender, RoutedEventArgs e) => Do(async () =>
  {
    if (release is not { } chosen || !installing.IsCompleted) return;
    var installer = File.Exists(ready) ? ready : await Download(chosen);
    // From another page, nothing would warn that everything is about to close: it waits for the user to come back here.
    if (installer is not null && IsVisible) await (installing = Launch(installer));
  }, sender);

  /// <summary>Returns the path of the installer, also kept in <see cref="ready"/>. Given up, nothing of it is left.</summary>
  async Task<string?> Download(Release chosen)
  {
    ready = null;
    using var cancel = transfer = new CancellationTokenSource();
    void Tell(long done)
    {
      Received.Text = Say($"{Format.Size(done)} sur {Format.Size(chosen.Size)}", $"{Format.Size(done)} of {Format.Size(chosen.Size)}");
      Amount.Value = 100.0 * done / chosen.Size;
    }

    try
    {
      Tell(0);
      ShowOffer();
      Clean();
      var installer = await Source.Fetch(chosen, Workshop, Tell, cancel.Token);
      cancel.Token.ThrowIfCancellationRequested();
      return ready = installer;
    }
    catch (Exception) when (cancel.IsCancellationRequested)
    {
      return null;
    }
    finally
    {
      // Otherwise, the page already shows something else.
      if (transfer == cancel)
      {
        transfer = null;
        ShowOffer();
      }
    }
  }

  /// <summary>
  /// The installer shows its progress, closes the host and this panel, then opens them again. Waiting for its end keeps the
  /// button disabled: a second click would start another one.
  /// </summary>
  static async Task Launch(string installer)
  {
    try
    {
      using var process = Process.Start(new ProcessStartInfo(installer, ["/SILENT", "/SP-", "/NORESTART"]) { UseShellExecute = false });
      if (process is not null) await process.WaitForExitAsync();
    }
    catch (Win32Exception error)
    {
      throw new IOException(Say($"L'installateur ne se lance pas (erreur {error.NativeErrorCode})", $"The installer does not start (error {error.NativeErrorCode})"), error);
    }
  }

  void Cancel(object sender, RoutedEventArgs e) => transfer?.Cancel();

  /// <summary>Erases the installer of the last update, unless it is still working.</summary>
  void Clean()
  {
    try
    {
      if (Directory.Exists(Workshop)) Directory.Delete(Workshop, true);
    }
    catch (Exception error) when (error is IOException or UnauthorizedAccessException)
    {
      // It will be for next time.
    }
  }

  // ----- Autres options -----

  async Task ReadPrevious()
  {
    previous = (await Session.Ask<Versions>(new { cmd = "versions" })).Previous;
    PreviousRow.Note = previous is null ? "" : $"Immich {Format.Release(previous)}";
    PreviousRow.Visibility = If(previous is not null);
  }

  void GoBack(object sender, RoutedEventArgs e) => Do(async () =>
  {
    var name = Format.Release(previous!);
    var title = Say($"Revenir à Immich {name} ?", $"Go back to Immich {name}?");
    var text = Say("Immich s'arrête quelques minutes. Une sauvegarde est faite avant.", "Immich stops for a few minutes. A backup is made first.");
    // The home page shows how the operation is going.
    if (await Confirm(title, text, Say("Revenir", "Go back"), () => Session.Order(new { cmd = "update", version = previous }))) Shell.Go(Section.Home);
  }, sender);

  void ChangeDaily(object? sender, EventArgs e) => Save(new { update = new { check = Daily.On } });
}
