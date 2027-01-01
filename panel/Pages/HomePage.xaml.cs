using System.Windows;
using System.Windows.Shapes;

namespace WindowsEdition.Panel.Pages;

/// <summary>État du serveur d'un coup d'œil, et ce qui attend l'utilisateur.</summary>
public sealed partial class HomePage : PageBase
{
  /// Adresse permanente donnée par Microsoft pour la dernière version.
  const string Runtime = "https://aka.ms/vc14/vc_redist.x64.exe";

  public HomePage() => InitializeComponent();

  public override void Show(Status status)
  {
    ShowMessages(status);
    ShowState(status);
    ShowTiles(status);
    Live.Visibility = If(status.IsUp);
    Addresses.Show(Controls.Address.Of(status));
    Services.ItemsSource = status.Components.Select(component => new Service(
      component.Label,
      component.Running,
      component.Running ? Format.Megabytes(component.PrivateMb) : Say("au repos", "idle"),
      component.Running ? Format.Percent(component.CpuPercent) : ""));
  }

  void ShowMessages(Status status)
  {
    OwnerBar.Shown = status.SetupNeeded;
    NetworkBar.Shown = status.LanBlocked;
    RecognitionBar.Say(status.MlProblem);
    (RuntimeButton.Visibility, ResourcesButton.Visibility) = (If(status.MlRuntimeMissing), If(!status.MlRuntimeMissing));
    UpdateBar.Say(status.Available is { } version ? Say($"Immich {version} est disponible.", $"Immich {version} is available.") : null);
    BackupBar.Say(status switch
    {
      { BlockedRestore: not null } => Say("Une restauration attend votre décision.", "A restore is waiting for your decision."),
      { Backup.Error: { } error } => Say($"La dernière sauvegarde a échoué : {error}.", $"The last backup failed: {error}."),
      { Copy.Error: { } error } => Say($"La dernière copie est incomplète : {error}.", $"The last copy is incomplete: {error}."),
      _ => null,
    });
  }

  void ShowState(Status status)
  {
    State.Text = status.Phase switch
    {
      Phase.Running => Say("Immich est en marche", "Immich is running"),
      Phase.Maintenance => Say("Immich est en maintenance", "Immich is in maintenance"),
      Phase.Starting => Say("Immich démarre", "Immich is starting"),
      Phase.Stopping => Say("Immich s'arrête", "Immich is stopping"),
      Phase.Failed => Say("Immich ne démarre pas", "Immich does not start"),
      _ => Say("Immich est arrêté", "Immich is stopped"),
    };
    Light.SetResourceReference(Shape.FillProperty, status.Mood.Light);
    Detail.Text = status.Phase switch
    {
      Phase.Running when Format.Parse(status.StartedAt) is { } start =>
        Say($"Version {status.Version}, démarrée {Format.Date(start)}", $"Version {status.Version}, started {Format.Date(start)}"),
      Phase.Starting or Phase.Failed when status.Message.Length > 0 => Format.Capital(status.Message),
      _ => $"Version {status.Version}",
    };
    Progress.Visibility = If(status.Phase is Phase.Starting or Phase.Stopping);
    OpenButton.Visibility = RestartButton.Visibility = If(status.IsUp);
    StartButton.Visibility = If(status.IsDown);
    StopButton.Visibility = If(status.IsUp || status.Phase == Phase.Starting);
    LogsButton.Visibility = If(status.Phase == Phase.Failed);
  }

  void ShowTiles(Status status)
  {
    var machine = status.Machine;
    var (free, total, cpu) = (Format.Megabytes(machine.FreeMb), Format.Megabytes(machine.TotalMb), Format.Percent(machine.CpuPercent));
    Memory.Value = Format.Megabytes(status.OwnMemory);
    Memory.Note = Say($"{free} libres sur {total}", $"{free} free of {total}");
    Processor.Value = Format.Percent(status.OwnCpu);
    Processor.Note = Say($"Toute la machine : {cpu}", $"Whole computer: {cpu}");
    (Room.Value, Room.Note) = Describe(status.Disks);
    (Work.Value, Work.Note) = Describe(status);
    var backup = Session.Settings.Backup;
    var daily = Say($"Chaque jour à {backup.Time}", $"Every day at {backup.Time}");
    var next = backup.Daily ? daily : Say("Sauvegarde quotidienne désactivée", "Daily backup is off");
    (LastBackup.Value, LastBackup.Note) = Describe(status.Backup.Running, status.Backup.Last, next);
    var copy = Session.Settings.Copy;
    next = copy is { Daily: true, Folder: not null } ? daily : Say("Photos et sauvegardes", "Photos and backups");
    (LastCopy.Value, LastCopy.Note) = Describe(status.Copy.Running, status.Copy.Last, status.Copy.Running ? Format.Size(status.Copy.Bytes) : next);
  }

  /// <summary>Travail qui tourne, ou quand il a réussi pour la dernière fois ; sinon, ce qui est prévu.</summary>
  static (string, string) Describe(bool running, string? last, string next) =>
    running ? (Say("En cours", "Running"), next)
    : Format.Parse(last) is { } date ? (Format.Capital(Format.Day(date, brief: true)), At(date))
    : (Say("Aucune", "None"), next);

  /// <summary>Le disque le plus rempli, puis l'autre s'il y en a deux.</summary>
  static (string, string) Describe(Disk[] disks)
  {
    if (disks.OrderBy(disk => disk.FreeMb).ToArray() is not [var first, .. var others]) return ("–", "");
    var rest = string.Concat(others.Select(disk => Say($", {Format.Megabytes(disk.FreeMb)} sur {disk.Letter}", $", {Format.Megabytes(disk.FreeMb)} on {disk.Letter}")));
    return (Format.Megabytes(first.FreeMb), Say($"Disque {first.Letter}{rest}", $"Drive {first.Letter}{rest}"));
  }

  /// <summary>« à 03:30 », « 2025, à 03:30 ».</summary>
  static string At(DateTime date) =>
    (date.Year == DateTime.Today.Year ? "" : $"{date.Year}, ") + Say($"à {date:HH:mm}", $"at {date:HH:mm}");

  /// <summary>Traitements en attente, sinon en cours, et ce qui les retient.</summary>
  static (string, string) Describe(Status status)
  {
    if (!status.IsUp) return ("–", status.Mood.Word);
    if (status.PauseText is { } pause) return (Say("En pause", "Paused"), Format.Capital(pause));
    var (active, waiting, failed) = (status.Queues.Active, status.Queues.Waiting, status.Queues.Failed);
    var failures = failed > 0 ? Format.Count(failed, Say("échec", "failure")) : null;
    if (active + waiting == 0) return (Say("À jour", "Up to date"), failures ?? Say("Rien en attente", "Nothing waiting"));
    var word = waiting > 0 ? Say("en attente", "waiting") : Say("en cours", "in progress");
    return (Format.Number(waiting > 0 ? waiting : active), failures is null ? word : $"{word}, {failures}");
  }

  void Share(object sender, RoutedEventArgs e) => Shell.Go(Section.Sharing);

  void GetRuntime(object sender, RoutedEventArgs e) => Do(() => Task.Run(() => Place.Open(Runtime)), sender);

  void OpenImmich(object sender, RoutedEventArgs e) => Do(async () => Place.Open(await Session.Ask<string>(new { cmd = "url" })), sender);

  void Start(object sender, RoutedEventArgs e) => Do(() => Session.Order("start"), sender);

  void Restart(object sender, RoutedEventArgs e) => Do(() => Session.Order("restart"), sender);

  void Stop(object sender, RoutedEventArgs e) => Do(() => Session.Order("stop"), sender);
}

/// <summary>Service d'Immich, tel que l'accueil le montre.</summary>
sealed record Service(string Label, bool Running, string Memory, string Processor)
{
  /// <summary>Ce qu'un lecteur d'écran dit de la ligne.</summary>
  public override string ToString() => $"{Label}{Say(" : ", ": ")}{Memory} {Processor}".TrimEnd();
}
