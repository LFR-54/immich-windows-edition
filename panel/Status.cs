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

/// <summary>Why background work is waiting.</summary>
public enum Pause
{
  User,
  Schedule,
  Memory,
  Disk,
  Playback,
  Trial,
}

public enum StepState
{
  Waiting,
  Running,
  Done,
  Failed,
}

/// <summary>Part of a start, of a stop or of a longer operation.</summary>
public sealed record Step(string Name, string Label, StepState State, double Seconds);

/// <summary>Status published by the host, as described by <c>host/src/status.rs</c>.</summary>
public sealed record Status
{
  public Phase Phase { get; init; }
  public string Message { get; init; } = "";

  /// <summary>Those of the operation under way, or of the last one.</summary>
  public Step[] Steps { get; init; } = [];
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

  /// <summary>Changes with the settings, whoever changed them.</summary>
  public long SettingsChanges { get; init; }
  public Machine Machine { get; init; } = new();

  /// <summary>Data drive, then the Windows drive if it is another one.</summary>
  public Disk[] Disks { get; init; } = [];
  public Component[] Components { get; init; } = [];
  public Queues Queues { get; init; } = new();
  public BackupState Backup { get; init; } = new();
  public CopyState Copy { get; init; } = new();
  public StoreState Store { get; init; } = new();

  /// <summary>More recent version found by the daily search.</summary>
  public string? Available { get; init; }
  public bool SetupNeeded { get; init; }
  public string? BlockedRestore { get; init; }

  /// <summary>The blocked restore was to bring the settings back too.</summary>
  public bool BlockedSettings { get; init; }
  public string? MlProblem { get; init; }
  public bool MlRuntimeMissing { get; init; }
  public Notice? Notice { get; init; }

  [JsonIgnore]
  public bool IsUp => Phase is Phase.Running or Phase.Maintenance;

  [JsonIgnore]
  public bool IsDown => Phase is Phase.Stopped or Phase.Failed;

  /// <summary>Neither up nor down: things change several times a second.</summary>
  [JsonIgnore]
  public bool IsMoving => Phase is Phase.Starting or Phase.Stopping;

  [JsonIgnore]
  public double OwnMemory => Components.Sum(component => (double)component.PrivateMb);

  [JsonIgnore]
  public double OwnCpu => Components.Sum(component => component.CpuPercent);

  /// <summary>The state in two words, and the theme color that shows it.</summary>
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

  /// <summary>Why background work is waiting; absent if it is moving forward.</summary>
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

/// <summary>Immich's background jobs.</summary>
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

/// <summary>Copy of the photos and backups to another folder.</summary>
public sealed record CopyState
{
  public bool Running { get; init; }
  public string? Last { get; init; }

  /// <summary>Added by the copy under way, otherwise by the last one.</summary>
  public long Files { get; init; }
  public long Bytes { get; init; }
  public string? Error { get; init; }
}

/// <summary>Remote storage of the photos.</summary>
public sealed record StoreState
{
  /// <summary>If absent, everything stays in the data folder.</summary>
  public string? Folder { get; init; }

  /// <summary>The files are coming back to this computer.</summary>
  public bool Returning { get; init; }

  /// <summary>The folder does not answer.</summary>
  public bool Away { get; init; }

  /// <summary>Still to be sent.</summary>
  public long Waiting { get; init; }
  public long WaitingBytes { get; init; }
  public long CacheBytes { get; init; }

  /// <summary>Kept in the cache until they are in the copy.</summary>
  public long Held { get; init; }

  /// <summary>Still to be brought back.</summary>
  public long Left { get; init; }

  /// <summary>Photos and videos that the last return did not find.</summary>
  public long Lost { get; init; }
  public string? Error { get; init; }
}

/// <summary>Last event the user must be told about.</summary>
public sealed record Notice(string Date, bool Good, string Text);

/// <summary>Measurement taken by the host at a given moment.</summary>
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

/// <summary>Versions present; the previous one is kept after an update.</summary>
public sealed record Versions(string? Previous);
