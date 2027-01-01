using System.Text.Json.Serialization;

namespace WindowsEdition.Panel;

public enum Phase
{
  Stopped,
  Starting,
  Running,
  Maintenance,
  Stopping,
  Failed,
}

/// <summary>Pourquoi les traitements attendent.</summary>
public enum Pause
{
  User,
  Schedule,
  Memory,
  Disk,
  Playback,
  Trial,
}

/// <summary>État publié par l'hôte, tel que le décrit <c>host/src/status.rs</c>.</summary>
public sealed record Status
{
  public Phase Phase { get; init; }
  public string Message { get; init; } = "";
  public Tongue Language { get; init; }
  public string Url { get; init; } = "";
  public string PublicUrl { get; init; } = "";
  public string[] Addresses { get; init; } = [];
  public bool LanBlocked { get; init; }
  public string Version { get; init; } = "";
  public string HostVersion { get; init; } = "";
  public string? StartedAt { get; init; }
  public Pause? Paused { get; init; }
  public string? PausedUntil { get; init; }
  public bool RestartNeeded { get; init; }

  /// <summary>Change avec les réglages, quel que soit celui qui les a changés.</summary>
  public long SettingsChanges { get; init; }
  public Machine Machine { get; init; } = new();

  /// <summary>Disque des données, puis celui de Windows s'il est différent.</summary>
  public Disk[] Disks { get; init; } = [];
  public Component[] Components { get; init; } = [];
  public Queues Queues { get; init; } = new();
  public BackupState Backup { get; init; } = new();
  public CopyState Copy { get; init; } = new();

  /// <summary>Version plus récente trouvée par la recherche quotidienne.</summary>
  public string? Available { get; init; }
  public bool SetupNeeded { get; init; }
  public string? BlockedRestore { get; init; }
  public string? MlProblem { get; init; }
  public bool MlRuntimeMissing { get; init; }
  public Notice? Notice { get; init; }

  [JsonIgnore]
  public bool IsUp => Phase is Phase.Running or Phase.Maintenance;

  [JsonIgnore]
  public bool IsDown => Phase is Phase.Stopped or Phase.Failed;

  [JsonIgnore]
  public double OwnMemory => Components.Sum(component => (double)component.PrivateMb);

  [JsonIgnore]
  public double OwnCpu => Components.Sum(component => component.CpuPercent);

  /// <summary>L'état en deux mots, et la couleur du thème qui le montre.</summary>
  [JsonIgnore]
  public (string Word, string Light) Mood => Phase switch
  {
    Phase.Running => (Say("En marche", "Running"), "SystemFillColorSuccessBrush"),
    Phase.Maintenance => (Say("En maintenance", "In maintenance"), "SystemFillColorCautionBrush"),
    Phase.Starting => (Say("Démarrage…", "Starting…"), "SystemFillColorAttentionBrush"),
    Phase.Stopping => (Say("Arrêt…", "Stopping…"), "SystemFillColorAttentionBrush"),
    Phase.Failed => (Say("En panne", "Failed"), "SystemFillColorCriticalBrush"),
    _ => (Say("Arrêté", "Stopped"), "SystemFillColorNeutralBrush"),
  };

  /// <summary>Pourquoi les traitements attendent ; absent s'ils avancent.</summary>
  [JsonIgnore]
  public string? PauseText => Paused switch
  {
    null => null,
    Pause.User when PausedUntil is { } time => Say($"à votre demande, jusqu'à {time}", $"at your request, until {time}"),
    Pause.User => Say("à votre demande", "at your request"),
    Pause.Schedule => Say("hors de la plage horaire", "outside the chosen hours"),
    Pause.Memory => Say("mémoire insuffisante", "not enough memory"),
    Pause.Disk => Say("disque presque plein", "drive almost full"),
    Pause.Playback => Say("lecture vidéo en cours", "video playing"),
    _ => Say("essai de la nouvelle version", "trying the new version"),
  };
}

public sealed record Machine
{
  public long TotalMb { get; init; }
  public long FreeMb { get; init; }
  public double CpuPercent { get; init; }
}

public sealed record Disk(string Name, long FreeMb, long TotalMb)
{
  [JsonIgnore]
  public string Letter => Name.TrimEnd(':');
}

public sealed record Component
{
  public string Name { get; init; } = "";
  public string Label { get; init; } = "";
  public bool Running { get; init; }
  public long PrivateMb { get; init; }
  public double CpuPercent { get; init; }
}

/// <summary>Tâches de fond d'Immich.</summary>
public sealed record Queues
{
  public long Active { get; init; }
  public long Waiting { get; init; }
  public long Failed { get; init; }
}

public sealed record BackupState
{
  public bool Running { get; init; }
  public string? Last { get; init; }
  public string? Error { get; init; }
}

/// <summary>Copie des photos et des sauvegardes dans un autre dossier.</summary>
public sealed record CopyState
{
  public bool Running { get; init; }
  public string? Last { get; init; }

  /// <summary>Ajoutés par la copie en cours, sinon par la dernière.</summary>
  public long Files { get; init; }
  public long Bytes { get; init; }
  public string? Error { get; init; }
}

/// <summary>Dernier événement dont l'utilisateur doit être informé.</summary>
public sealed record Notice(string Date, bool Good, string Text);

/// <summary>Mesure prise par l'hôte à un instant donné.</summary>
public sealed record Sample(long Time, double Cpu, double OwnCpu, double OwnMb, double FreeMb);

public sealed record Backup
{
  public string Name { get; init; } = "";
  public long Size { get; init; }
  public string Created { get; init; } = "";
  public string Reason { get; init; } = "";
  public string Version { get; init; } = "";
}

public sealed record Backups(string Folder, Backup[] Items);

/// <summary>Versions présentes ; la précédente est gardée après une mise à jour.</summary>
public sealed record Versions(string? Previous);
