using System.IO;
using System.Windows;
using System.Windows.Controls;
using WindowsEdition.Panel.Controls;

namespace WindowsEdition.Panel.Pages;

/// <summary>Language, startup, network, data: what is set once.</summary>
public sealed partial class OptionsPage : PageBase
{
  const int ShortestPassword = 8;

  static (string Folder, string Label)[] Parts =>
  [
    ("media", Say("photos envoyées, aperçus et vidéos converties", "uploaded photos, previews and converted videos")),
    ("db", Say("base de données", "database")),
    ("models", Say("modèles de l'IA", "AI models")),
    ("backups", Say("sauvegardes", "backups")),
    ("logs", Say("journaux", "logs")),
  ];

  public OptionsPage()
  {
    InitializeComponent();
    // Each language has its own name: it can be found even without reading the other.
    Spoken.Offer(tongue => (Tongue)tongue == Tongue.Fr ? "Français" : "English", (double)Tongue.Fr, (double)Tongue.En);
  }

  public override void Open()
  {
    Port.Reset();
    base.Open();
    DataRow.Note = Shell.Place.Data;
    Do(async () => Autostart.On = await Session.Ask<bool>(new { cmd = "autostart" }));
  }

  public override void Show(Status status)
  {
    Versions.Text = Say($"{Product.Name} {status.Version}, avec Immich {Format.Immich(status.Version)}", $"{Product.Name} {status.Version}, with Immich {Format.Immich(status.Version)}");
    PasswordButton.IsEnabled = status is { Phase: Phase.Running, SetupNeeded: false };
  }

  public override void Fill(Settings settings)
  {
    Spoken.Value = (double)Now.Tongue;
    StartServer.On = settings.Startup.StartServer;
    Firewall.On = settings.Web.CheckFirewall;
    Port.Keep(settings.Web.Port.ToString());
    Compare();
  }

  /// <summary>The host changes language; the window follows as soon as it reads the status again.</summary>
  void ChangeLanguage(object? sender, EventArgs e) => Save(new { language = (Tongue)Spoken.Value == Tongue.Fr ? "fr" : "en" });

  void ChangeAutostart(object? sender, EventArgs e) => Do(async () => Autostart.On = await Session.Ask<bool>(new { cmd = "autostart", enabled = Autostart.On }));

  void ChangeStart(object? sender, EventArgs e) => Save(new { startup = new { startServer = StartServer.On } });

  void ChangeFirewall(object? sender, EventArgs e) => Save(new { web = new { checkFirewall = Firewall.On } });

  void Typed(object sender, TextChangedEventArgs e) => Compare();

  void Compare() => Keep.IsEnabled = Port.Edited && ushort.TryParse(Port.Text, out _);

  void KeepPort(object sender, RoutedEventArgs e) => Save(new { web = new { port = ushort.Parse(Port.Take()) } });

  void ChangePassword(object sender, RoutedEventArgs e) => Do(async () =>
  {
    var everywhere = new CheckBox { Content = Say("Déconnecter aussi les appareils de ce compte", "Sign out this account on all devices"), Margin = new Thickness(0, 12, 0, 0) };
    var email = "";
    var done = await AskSecret(new Dialog { Title = Say("Nouveau mot de passe", "New password"), Yes = Say("Changer", "Change") }, null, Say("Mot de passe", "Password"), ShortestPassword, twice: true,
      async password => email = await Session.Ask<string>(new { cmd = "password", password, disconnect = everywhere.IsChecked }), everywhere);
    if (done) await Tell(Say("Mot de passe changé", "Password changed"), Say($"Compte : {email}", $"Account: {email}"));
  }, sender);

  void OpenData(object sender, RoutedEventArgs e) => Place.Open(Shell.Place.Data);

  void Measure(object sender, RoutedEventArgs e) => Do(async () =>
  {
    var place = Shell.Place;
    SizeRow.Note = Say("Mesure en cours…", "Measuring…");
    var parts = Parts;
    var (sizes, free) = await Task.Run(() =>
      (Array.ConvertAll(parts, part => Weigh(place.Folder(part.Folder))), new DriveInfo(place.Data).AvailableFreeSpace));
    var details = Format.Capital(string.Join(", ", parts.Zip(sizes, (part, size) => $"{part.Label} {Format.Size(size)}")));
    var (total, left) = (Format.Size(sizes.Sum()), Format.Size(free));
    SizeRow.Note = $"{Say($"{total}, {left} libres sur ce disque", $"{total}, {left} free on this drive")}\n{details}";
  }, sender);

  /// <summary>Size of a folder, without following the links that would lead elsewhere.</summary>
  static long Weigh(string folder)
  {
    var options = new EnumerationOptions { RecurseSubdirectories = true, AttributesToSkip = FileAttributes.ReparsePoint, IgnoreInaccessible = true };
    return Directory.Exists(folder) ? new DirectoryInfo(folder).EnumerateFiles("*", options).Sum(file => file.Length) : 0;
  }

  void OpenGuide(object sender, RoutedEventArgs e) => Place.Open(Path.Combine(Shell.Place.Root, "guide", Say("index.html", "english.html")));

  void OpenLicences(object sender, RoutedEventArgs e) => Place.Open(Path.Combine(Shell.Place.Root, "licences"));

  void OpenImmichSite(object sender, RoutedEventArgs e) => Place.Open("https://immich.app");
}
