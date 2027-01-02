using System.IO;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;
using WindowsEdition.Panel.Controls;

namespace WindowsEdition.Panel.Pages;

/// <summary>Language, startup, network, storage, data: what is set once.</summary>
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
    Cache.Offer(Format.Megabytes, 1024, 2048, 5120, 10240, 20480, 51200, 102400);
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
    ResetButton.IsEnabled = !status.IsMoving;
    ShowStore(status);
  }

  void ShowStore(Status status)
  {
    var store = status.Store;
    var set = store.Folder is not null;
    StoreRow.Note = store.Folder ?? Say($"{Shell.Place.Folder("media")}\nSur ce PC", $"{Shell.Place.Folder("media")}\nOn this computer");
    (ChooseButton.Visibility, OpenStoreButton.Visibility) = (If(!set), If(set));
    (ReturnButton.Visibility, StayButton.Visibility) = (If(set && !store.Returning), If(store.Returning));
    SendRow.Visibility = CacheRow.Visibility = If(set);
    SendRow.Header = store.Returning ? Say("Retour sur ce PC", "Coming back to this computer") : Say("Envoi", "Sending");
    SendRow.Note = Describe(status);
    SendRow.Busy = status.IsUp && !store.Away && (store.Returning || store.Waiting > 0);
    var used = Format.Size(store.CacheBytes);
    CacheRow.Note = Say($"{used} occupés", $"{used} used");
  }

  static string Describe(Status status) => status.Store switch
  {
    _ when !status.IsUp => Say("Immich est arrêté", "Immich is stopped"),
    { Away: true } store => $"{Format.Sentence(store.Error ?? Say("Dossier absent", "Folder missing"))} {Say("Les nouvelles photos attendent sur ce PC.", "New photos wait on this computer.")}",
    { Returning: true } store => Say($"{Format.Count(store.Left, "fichier")} à ramener", $"{Format.Count(store.Left, "file")} left") + (store.Error is { } error ? $". {Format.Sentence(error)}" : ""),
    { Error: { } error } => Format.Sentence(error),
    { Waiting: > 0 } store => Say($"{Format.Count(store.Waiting, "fichier")} à envoyer, {Format.Size(store.WaitingBytes)}", $"{Format.Count(store.Waiting, "file")} to send, {Format.Size(store.WaitingBytes)}"),
    { Held: > 0 } store => Say($"À jour. {Format.Count(store.Held, "fichier")} à copier avant de quitter le cache", $"Up to date. {Format.Count(store.Held, "file")} to copy before leaving the cache"),
    { Lost: > 0 } store => Say($"Retour incomplet, il manque {Format.Count(store.Lost, "fichier")}", $"Return incomplete, {Format.Count(store.Lost, "file")} missing"),
    _ => Say("À jour", "Up to date"),
  };

  public override void Fill(Settings settings)
  {
    Spoken.Value = (double)Now.Tongue;
    StartServer.On = settings.Startup.StartServer;
    Firewall.On = settings.Web.CheckFirewall;
    Cache.Value = settings.Store.CacheMb;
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

  // ----- Photos and videos -----

  void ChooseStore(object sender, RoutedEventArgs e) => Do(async () =>
  {
    var chooser = new OpenFolderDialog { Title = Say("Dossier de stockage des photos et des vidéos", "Storage folder of the photos and videos") };
    if (chooser.ShowDialog() == true) await UseStore(chooser.FolderName);
  }, sender);

  /// <summary>Explains, then moves the library to this folder. One that already holds a library leads to a question.</summary>
  public async Task UseStore(string folder)
  {
    var answer = new StoreAnswer(null, null);
    var title = Say("Stocker les photos dans ce dossier ?", "Store the photos in this folder?");
    var text = Say(
      $"{folder}\n\nLes photos, les vidéos converties et les grands aperçus y sont envoyés, relus, puis retirés de ce PC. Les plus récents restent dans le cache.\n\nCe dossier devient le seul exemplaire de vos photos : réglez aussi la copie, dans Sauvegardes. Immich redémarre.",
      $"{folder}\n\nPhotos, converted videos and large previews are sent there, read again, then removed from this computer. The most recent ones stay in the cache.\n\nThis folder becomes the only place that holds your photos: set up the copy too, in Backups. Immich restarts.");
    var done = await Confirm(title, text, Say("Utiliser ce dossier", "Use this folder"), async () => answer = await Session.Ask<StoreAnswer>(new { cmd = "store", folder }));
    if (done && answer.Occupied is { } library)
    {
      title = Say("Reprendre cette photothèque ?", "Take over this library?");
      text = Say(
        $"{library}\n\nCe dossier contient déjà les photos d'une installation d'Immich. Reprenez-le seulement si c'est la vôtre, et si l'ancienne ne s'en sert plus.",
        $"{library}\n\nThis folder already holds the photos of an Immich installation. Take it over only if it is yours, and if the old one no longer uses it.");
      await Confirm(title, text, Say("Reprendre", "Take over"), () => Session.Ask<StoreAnswer>(new { cmd = "store", folder, adopt = true }));
    }
    await Session.Refresh();
  }

  void OpenStore(object sender, RoutedEventArgs e) => Do(() => Task.Run(() => Place.Open(Session.Status!.Store.Folder!)), sender);

  void BringBack(object sender, RoutedEventArgs e) => Do(async () =>
  {
    if (Session.Status?.Store is not { Folder: { } folder } store) return;
    if (store.Away)
    {
      await Confirm(Say("Continuer sans ce dossier ?", "Go on without this folder?"), Say(
        $"{folder} ne répond pas. S'il doit revenir, attendez.\n\nS'il est perdu, Immich continue sans lui : les photos qui n'étaient plus que là-bas manqueront.",
        $"{folder} does not answer. If it is coming back, wait.\n\nIf it is lost, Immich goes on without it: the photos that were only there will be missing."),
        Say("Continuer sans lui", "Go on without it"), () => Session.Order(new { cmd = "store-off", force = true }), danger: true);
      return;
    }
    if (store.Lost > 0)
    {
      var partial = new CheckBox { Content = Say("Terminer même s'ils manquent encore", "Finish even if they are still missing") };
      await Shell.Ask(new Dialog
      {
        Title = Say("Recommencer le retour ?", "Try again?"),
        Yes = Say("Recommencer", "Try again"),
        Content = new StackPanel
        {
          Children =
          {
            Words(Say(
              $"Il manque {Format.Count(store.Lost, "fichier")} sur ce PC et dans {folder}. Cherchez dans la corbeille du cloud, et remettez à sa place ce que vous y trouvez. Les noms sont dans le journal.",
              $"{Format.Count(store.Lost, "file")} cannot be found on this computer or in {folder}. Look in the trash of the cloud, and put back what you find there. The names are in the log."), below: 12),
            partial,
          },
        },
        Accept = () => Session.Order(new { cmd = "store-off", partial = partial.IsChecked }),
      });
      return;
    }
    await Confirm(Say("Ramener les fichiers sur ce PC ?", "Bring the files back to this computer?"), Say(
      $"Immich reste utilisable pendant ce temps. Les fichiers restent aussi dans {folder} : vous pourrez les supprimer ensuite.",
      $"Immich can be used meanwhile. The files also stay in {folder}: you can delete them afterwards."),
      Say("Ramener", "Bring back"), () => Session.Order("store-off"));
  }, sender);

  void StayThere(object sender, RoutedEventArgs e) => Do(() => Session.Order("store-keep"), sender);

  void ChangeCache(object? sender, EventArgs e) => Save(new { store = new { cacheMb = Cache.Value } });

  // ----- Data -----

  void OpenData(object sender, RoutedEventArgs e) => Place.Open(Shell.Place.Data);

  /// <summary>Starts again from an empty Immich. Nothing is pressed by default.</summary>
  void Reset(object sender, RoutedEventArgs e) => Do(async () =>
  {
    var text = Say(
      "Comptes, albums, visages, descriptions et réglages d'Immich sont effacés. Une sauvegarde est faite avant. Les dossiers de vos bibliothèques externes ne sont pas touchés.",
      "Accounts, albums, faces, descriptions and settings of Immich are erased. A backup is made first. The folders of your external libraries are not touched.");
    var store = Session.Status?.Store.Folder;
    if (store is not null) text += Say($"\n\nDans {store}, les fichiers sont mis de côté, pas effacés.", $"\n\nIn {store}, the files are set aside, not erased.");
    if (Session.Settings.Web.PublicUrl.Length > 0) text += Say(
      "\n\nCoupez d'abord l'accès à distance : le premier visiteur pourrait créer le compte administrateur.",
      "\n\nTurn off remote access first: the first visitor could create the administrator account.");
    var photos = new CheckBox
    {
      Content = store is null
        ? Say("Garder les photos envoyées, dans un dossier à part", "Keep the uploaded photos, in a separate folder")
        : Say("Garder les photos encore sur ce PC, dans un dossier à part", "Keep the photos still on this computer, in a separate folder"),
      IsChecked = true,
    };
    var settings = new CheckBox { Content = Say($"Réinitialiser aussi les réglages d'{Product.Name}", $"Also reset the settings of {Product.Name}") };
    var dialog = new Dialog
    {
      Title = Say("Réinitialiser Immich ?", "Reset Immich?"),
      Yes = Say("Réinitialiser", "Reset"),
      Danger = true,
      Content = new StackPanel
      {
        Children =
        {
          Words(text, below: 12),
          photos,
          settings,
        },
      },
      Accept = () => Session.Order(new { cmd = "reset", keepPhotos = photos.IsChecked, settings = settings.IsChecked }),
    };
    if (await Shell.Ask(dialog)) Shell.Go(Section.Home);
  }, sender);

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

/// <summary>Folder kept by the host, or the one that already holds a library.</summary>
public sealed record StoreAnswer(string? Folder, string? Occupied);
