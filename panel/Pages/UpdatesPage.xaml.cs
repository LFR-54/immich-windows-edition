using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Shapes;
using WindowsEdition.Panel.Controls;
using Path = System.IO.Path;

namespace WindowsEdition.Panel.Pages;

/// <summary>Version installée, version suivante, et de quoi passer de l'une à l'autre.</summary>
public sealed partial class UpdatesPage : PageBase
{
  /// Dernière version publiée, si elle est plus récente que celle-ci.
  Release? release;

  /// Installateur reçu et vérifié, qui n'a plus qu'à être lancé.
  string? ready;

  /// Dernière recherche qui a abouti.
  DateTime? searched;

  /// Version installée et endroit où chercher la suivante. Quand l'une change, tout est à relire.
  (string Version, string Address)? shown;

  string? previous;

  /// Présent pendant un téléchargement.
  CancellationTokenSource? transfer;

  /// Fin du dernier installateur lancé. Commune à toutes les pages : changer de langue les refait, sans l'arrêter.
  static Task installing = Task.CompletedTask;

  /// Numéro de la dernière recherche : la réponse d'une autre arrive trop tard et ne compte plus.
  int turn;

  bool searching;

  public UpdatesPage() => InitializeComponent();

  string Address => Feed.Choose(Session.Settings.Update.Feed);

  Feed Source => new(Address, Shell.Publisher);

  /// Où l'installateur est copié avant d'être lancé.
  string Workshop => Path.Combine(Shell.Place.Folder("tmp"), "installateur");

  /// <summary>Chaque visite relance la recherche, sauf si un installateur arrive ou attend.</summary>
  public override void Open()
  {
    base.Open();
    if (transfer is null && ready is null) shown = null;
  }

  /// <summary>Personne ne verra la fin de ce téléchargement.</summary>
  public override void Leave() => transfer?.Cancel();

  public override void Show(Status status)
  {
    InstallButton.IsEnabled = transfer is null && installing.IsCompleted;
    if (shown == (status.Version, Address)) return;
    shown = (status.Version, Address);
    NotesRow.Note = $"Version {status.Version}";
    Do(ReadPrevious);
    // Un téléchargement en cours vient d'un autre endroit, ou visait une autre version.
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

  // ----- État -----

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
    // Un seul bouton en couleur : celui de la mise à jour, quand il y en a une.
    SearchButton.SetResourceReference(StyleProperty, release is null ? "LargePrimary" : "Large");
    Offer.Visibility = If(release is not null);
    PreviousRow.IsEnabled = transfer is null;
  }

  /// <summary>Programme construit sans adresse : il n'y a rien à chercher.</summary>
  void ShowNothing()
  {
    // Une recherche est peut-être encore en route.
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
    // Depuis une autre page, rien ne préviendrait que tout va se fermer : il attend qu'on revienne ici.
    if (installer is not null && IsVisible) await (installing = Launch(installer));
  }, sender);

  /// <summary>Rend le chemin de l'installateur, aussi gardé dans <see cref="ready"/>. Abandonné, il n'en reste rien.</summary>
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
      // Sinon, la page montre déjà autre chose.
      if (transfer == cancel)
      {
        transfer = null;
        ShowOffer();
      }
    }
  }

  /// <summary>
  /// L'installateur montre son avancement, ferme l'hôte et ce panneau, puis les rouvre. Attendre sa fin garde le bouton
  /// inactif : un second clic en lancerait un autre.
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

  /// <summary>Efface l'installateur de la dernière mise à jour, sauf s'il travaille encore.</summary>
  void Clean()
  {
    try
    {
      if (Directory.Exists(Workshop)) Directory.Delete(Workshop, true);
    }
    catch (Exception error) when (error is IOException or UnauthorizedAccessException)
    {
      // Ce sera pour la prochaine fois.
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
    // L'accueil montre où en est l'opération.
    if (await Confirm(title, text, Say("Revenir", "Go back"), () => Session.Order(new { cmd = "update", version = previous }))) Shell.Go(Section.Home);
  }, sender);

  void ChangeDaily(object? sender, EventArgs e) => Save(new { update = new { check = Daily.On } });
}
