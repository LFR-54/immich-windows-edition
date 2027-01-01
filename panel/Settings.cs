namespace WindowsEdition.Panel;

/// <summary>Réglages de l'hôte, tels que les décrit <c>host/src/settings.rs</c>. Un changement s'envoie par morceaux.</summary>
public sealed record Settings
{
  /// <summary>Absente, l'hôte suit la langue de Windows.</summary>
  public Tongue? Language { get; init; }
  public Web Web { get; init; } = new();
  public Limits Limits { get; init; } = new();
  public Startup Startup { get; init; } = new();
  public Recognition Ml { get; init; } = new();
  public BackupSettings Backup { get; init; } = new();
  public CopySettings Copy { get; init; } = new();
  public UpdateSettings Update { get; init; } = new();
}

public sealed record Web
{
  public int Port { get; init; }
  public bool Lan { get; init; }
  public bool CheckFirewall { get; init; }
  public string PublicUrl { get; init; } = "";
}

public sealed record Limits
{
  public double CpuPercent { get; init; }
  public double PlaybackPercent { get; init; }
  public double MinFreeMb { get; init; }
  public double MaxHeavyMb { get; init; }
  public string[]? Window { get; init; }
}

public sealed record Startup
{
  public bool StartServer { get; init; }
}

public sealed record Recognition
{
  public bool Enabled { get; init; }
  public double IdleMinutes { get; init; }
}

public sealed record BackupSettings
{
  public bool Daily { get; init; }
  public string Time { get; init; } = "";
  public double Keep { get; init; }
  public string? Folder { get; init; }
}

public sealed record CopySettings
{
  public bool Daily { get; init; }
  public string? Folder { get; init; }
}

public sealed record UpdateSettings
{
  public bool Check { get; init; }
  public string Feed { get; init; } = "";
}
