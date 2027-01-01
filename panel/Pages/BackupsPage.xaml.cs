using System.IO;
using System.Windows;
using System.Windows.Controls;
using Microsoft.Win32;
using WindowsEdition.Panel.Controls;

namespace WindowsEdition.Panel.Pages;

/// <summary>Sauvegarder, restaurer, emporter une sauvegarde ailleurs.</summary>
public sealed partial class BackupsPage : PageBase
{
  const int ShortestPassphrase = 10;

  static string Passphrase => Say("Phrase secrète", "Passphrase");

  static string FileKind => $"{Say($"Sauvegarde d'{Product.Name}", $"{Product.Name} backup")}|*.iwe;*.vitrine";

  /// Ce qui a pu ajouter une sauvegarde : quand l'un des deux change, la liste est à relire.
  (string?, Notice?) seen;

  public BackupsPage()
  {
    InitializeComponent();
    Time.Offer(Format.Clock, Enumerable.Range(0, 48).Select(index => index * 30.0));
    Keep.Offer(count => count.ToString("0"), 3, 7, 14, 30, 90);
  }

  public override void Show(Status status)
  {
    var backup = status.Backup;
    Refused.Shown = status.BlockedRestore is not null;
    Failure.Say(backup.Error is { } error ? Format.Sentence(error) : null);
    Now.Note = backup.Running ? Say("En cours", "Running")
      : Format.Parse(backup.Last) is { } date ? Format.Capital(Format.Date(date))
      : Say("Aucune", "None");
    Now.Busy = backup.Running;
    SaveButton.IsEnabled = status.IsUp && !backup.Running;
    Show(status.Copy);
    if (seen == (backup.Last, status.Notice)) return;
    seen = (backup.Last, status.Notice);
    Reload();
  }

  void Show(CopyState copy)
  {
    Missing.Say(copy.Error is { } error ? Format.Sentence(error) : null);
    var added = copy.Files > 0 ? $", {Format.Count(copy.Files, Say("fichier", "file"))}, {Format.Size(copy.Bytes)}" : "";
    CopyRow.Note = copy.Running ? Say("En cours", "Running") + added
      : Format.Parse(copy.Last) is { } date ? Format.Capital(Format.Date(date)) + added
      : Say("Aucune", "None");
    CopyRow.Busy = copy.Running;
    (CopyButton.Visibility, StopButton.Visibility) = (If(!copy.Running), If(copy.Running));
  }

  public override void Fill(Settings settings)
  {
    var copy = settings.Copy;
    DailyCopy.On = copy is { Daily: true, Folder: not null };
    DailyCopyRow.IsEnabled = CopyButton.IsEnabled = copy.Folder is not null;
    TargetButton.Visibility = If(copy.Folder is not null);
    TargetRow.Note = copy.Folder ?? Say("Un autre disque, ou un cloud monté par RaiDrive", "Another drive, or a cloud mounted by RaiDrive");
    ChooseButton.Content = copy.Folder is null ? Say("Choisir…", "Choose…") : Say("Modifier…", "Change…");
    var backup = settings.Backup;
    Daily.On = backup.Daily;
    Time.Value = Format.Minutes(backup.Time);
    Keep.Value = backup.Keep;
    KeepRow.Visibility = If(backup.Daily);
    // La copie part à la même heure, même seule.
    Time.Visibility = If(backup.Daily || DailyCopy.On);
    DailyCopyRow.Note = backup.Daily ? Say("Après la sauvegarde", "After the backup") : Say($"À {backup.Time}", $"At {backup.Time}");
    MediaRow.Note = Shell.Place.Folder("media");
    Reload();
  }

  async void Reload()
  {
    try
    {
      var (folder, items) = await Session.Ask<Backups>(new { cmd = "backups" });
      var near = Path.GetPathRoot(folder) == Path.GetPathRoot(Shell.Place.Data);
      FolderRow.Note = near ? $"{folder}\n{Say("Même disque que les données", "Same drive as the data")}" : folder;
      Items.Children.Clear();
      foreach (var item in items) Items.Children.Add(Line(item));
      (Items.Visibility, Empty.Visibility) = (If(items.Length > 0), If(items.Length == 0));
    }
    catch (IOException)
    {
      // L'hôte vient de se fermer : la fenêtre le dit déjà.
    }
  }

  Setting Line(Backup backup)
  {
    var restore = new Button { Content = Say("Restaurer…", "Restore…") };
    restore.Click += (_, _) => Do(() => Restore(backup), restore);
    var (export, delete) = (new MenuItem { Header = Say("Exporter…", "Export…") }, new MenuItem { Header = Say("Supprimer…", "Delete…") });
    export.Click += (_, _) => Do(() => Export(backup));
    delete.Click += (_, _) => Do(() => Delete(backup));
    var more = new MenuButton { Margin = new Thickness(4, 0, -6, 0), ContextMenu = new ContextMenu { Items = { export, delete } } };
    var reason = backup.Reason switch
    {
      "daily" => Say("Quotidienne", "Daily"),
      "manual" => Say("À votre demande", "At your request"),
      "safety" => Say("Avant une mise à jour ou une restauration", "Before an update or a restore"),
      _ => Say("Importée", "Imported"),
    };
    return new Setting
    {
      Header = Describe(backup),
      Note = $"{reason}, {Format.Size(backup.Size)}, version {Format.Release(backup.Version)}",
      Content = new StackPanel { Orientation = Orientation.Horizontal, Children = { restore, more } },
    };
  }

  static string Describe(Backup backup) => Format.Parse(backup.Created) is { } date ? Format.Capital(Format.Date(date)) : backup.Name;

  async Task Restore(Backup backup)
  {
    var database = new CheckBox { Content = Say("Albums, visages, descriptions et comptes", "Albums, faces, descriptions and accounts"), IsChecked = true };
    var settings = new CheckBox { Content = Say($"Réglages d'{Product.Name}", $"{Product.Name} settings") };
    var dialog = new Dialog
    {
      Title = Say("Restaurer cette sauvegarde ?", "Restore this backup?"),
      Yes = Say("Restaurer", "Restore"),
      Content = new StackPanel
      {
        Children =
        {
          Words(Say($"{Describe(backup)}. Immich s'arrête quelques minutes. L'état actuel est sauvegardé avant.", $"{Describe(backup)}. Immich stops for a few minutes. The current state is backed up first."), below: 12),
          database,
          settings,
        },
      },
    };
    void Compare(object sender, RoutedEventArgs e) => dialog.Ready = database.IsChecked == true || settings.IsChecked == true;
    foreach (var box in (CheckBox[])[database, settings])
    {
      box.Checked += Compare;
      box.Unchecked += Compare;
    }
    dialog.Accept = () => Session.Order(new { cmd = "restore", name = backup.Name, database = database.IsChecked, settings = settings.IsChecked });
    // L'accueil montre où en est l'opération.
    if (await Shell.Ask(dialog)) Shell.Go(Section.Home);
  }

  void Replace(object sender, RoutedEventArgs e) => Do(async () =>
  {
    if (Session.Status?.BlockedRestore is not { } name) return;
    await Session.Order(new { cmd = "restore", name, replace = true });
    Shell.Go(Section.Home);
  }, sender);

  void GiveUp(object sender, RoutedEventArgs e) => Do(() => Session.Order("restore-cancel"), sender);

  Task Delete(Backup backup) => Confirm(Say("Supprimer cette sauvegarde ?", "Delete this backup?"), Say($"{Describe(backup)}. Suppression définitive.", $"{Describe(backup)}. This cannot be undone."), Say("Supprimer", "Delete"), async () =>
  {
    await Session.Order(new { cmd = "delete-backup", name = backup.Name });
    Reload();
  }, danger: true);

  async Task Export(Backup backup)
  {
    var chooser = new SaveFileDialog { Title = Say("Exporter la sauvegarde", "Export the backup"), FileName = $"{Product.Name} {backup.Created[..10]}", DefaultExt = ".iwe", Filter = FileKind };
    if (chooser.ShowDialog() != true) return;
    var text = Say("Elle chiffre la sauvegarde et ne peut pas être retrouvée : notez-la.", "It encrypts the backup and cannot be recovered: write it down.");
    var dialog = new Dialog { Title = Say("Choisissez une phrase secrète", "Choose a passphrase"), Yes = Say("Exporter", "Export") };
    await AskSecret(dialog, text, Passphrase, ShortestPassphrase, twice: true, passphrase =>
      Session.Order(new { cmd = "export", name = backup.Name, file = chooser.FileName, passphrase }));
  }

  void Import(object sender, RoutedEventArgs e) => Do(async () =>
  {
    var chooser = new OpenFileDialog { Title = Say("Importer une sauvegarde", "Import a backup"), Filter = FileKind };
    if (chooser.ShowDialog() != true) return;
    var text = Say("Celle choisie lors de l'export.", "The one chosen for the export.");
    await AskSecret(new Dialog { Title = Passphrase, Yes = Say("Importer", "Import") }, text, Passphrase, ShortestPassphrase, twice: false, passphrase =>
      Session.Order(new { cmd = "import", file = chooser.FileName, passphrase }));
    Reload();
  }, sender);

  void BackUp(object sender, RoutedEventArgs e) => Do(() => Session.Order("backup"));

  void ChangeDaily(object? sender, EventArgs e) => Save(new { backup = new { daily = Daily.On } });

  void ChangeTime(object? sender, EventArgs e) => Save(new { backup = new { time = Format.Clock(Time.Value) } });

  void ChangeKeep(object? sender, EventArgs e) => Save(new { backup = new { keep = Keep.Value } });

  void ChangeFolder(object sender, RoutedEventArgs e)
  {
    var chooser = new OpenFolderDialog { Title = Say("Dossier des sauvegardes", "Backup folder") };
    if (chooser.ShowDialog() == true) Save(new { backup = new { folder = chooser.FolderName } });
  }

  void OpenFolder(object sender, RoutedEventArgs e) => Do(async () => Place.Open((await Session.Ask<Backups>(new { cmd = "backups" })).Folder), sender);

  void CopyAll(object sender, RoutedEventArgs e) => Do(() => Session.Order("copy"));

  void StopCopy(object sender, RoutedEventArgs e) => Do(() => Session.Order("copy-stop"));

  void ChangeDailyCopy(object? sender, EventArgs e) => Save(new { copy = new { daily = DailyCopy.On } });

  void ChangeTarget(object sender, RoutedEventArgs e)
  {
    var chooser = new OpenFolderDialog { Title = Say("Dossier de la copie", "Copy folder") };
    if (chooser.ShowDialog() == true) SaveTarget(chooser.FolderName);
  }

  /// <summary>Le premier dossier choisi met la copie en marche ; les suivants ne changent que l'endroit.</summary>
  public void SaveTarget(string folder)
  {
    var first = Session.Settings.Copy.Folder is null;
    Save(first ? new { copy = new { folder, daily = true } } : new { copy = new { folder } });
  }

  void OpenTarget(object sender, RoutedEventArgs e) => Do(() => Task.Run(() => Place.Open(Session.Settings.Copy.Folder!)), sender);

  void OpenMedia(object sender, RoutedEventArgs e) => Place.Open(Shell.Place.Folder("media"));
}
