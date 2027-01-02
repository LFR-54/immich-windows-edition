using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;
using WindowsEdition.Panel;
using static WindowsEdition.Panel.Speech;

namespace PanelTest;

/// <summary>
/// Answers the panel as the host would. The library is invented; the processor, the memory and the curves are what a real
/// server measured (<c>measures.json</c>, written by <c>tests/host/record.mjs</c>).
/// </summary>
sealed class FakeHost : IHost
{
  /// <summary>Installed version, the one the most recent notes describe.</summary>
  public static readonly string Installed = Releases.Edition[0].Version;

  static readonly string Now = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss");

  static readonly JsonObject Measures = Parse(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "measures.json")));

  /// The last measurement is the one of this moment.
  readonly long end = DateTimeOffset.Now.ToUnixTimeMilliseconds();

  /// Same names and same shapes as `host/src/status.rs`.
  public JsonObject Status { get; } = Parse($$"""
    {
      "phase": "running", "message": "", "language": "{{(Speech.Now.Tongue == Tongue.Fr ? "fr" : "en")}}", "url": "http://localhost:2283", "publicUrl": "{{Say("https://photos.exemple.fr", "https://photos.example.com")}}",
      "addresses": ["http://192.168.1.20:2283"], "lanBlocked": false, "version": "{{Installed}}", "hostVersion": "0.1.0",
      "startedAt": "{{Now}}", "paused": null, "pausedUntil": null, "restartNeeded": false, "settingsChanges": 1,
      "machine": {{Measures["machine"]!.ToJsonString()}}, "steps": [],
      "disks": [{ "name": "A:", "freeMb": 21504, "totalMb": 102400 }, { "name": "C:", "freeMb": 65536, "totalMb": 256000 }],
      "components": [],
      "queues": { "active": 4, "waiting": 12806, "failed": 3 },
      "backup": { "running": false, "last": "{{Now}}", "error": null },
      "copy": { "running": false, "last": "{{Now}}", "files": 124, "bytes": 3435973836, "error": null }, "available": null,
      "store": { "folder": null, "returning": false, "away": false, "waiting": 0, "waitingBytes": 0, "cacheBytes": 0, "held": 0, "left": 0, "lost": 0, "error": null },
      "setupNeeded": false, "blockedRestore": null, "blockedSettings": false, "mlProblem": null, "mlRuntimeMissing": false, "notice": null
    }
    """);

  /// Same names and same shapes as `host/src/settings.rs`.
  public JsonObject Settings { get; private set; } = Parse($$"""
    {
      "web": { "port": 2283, "lan": true, "checkFirewall": true, "publicUrl": "{{Say("https://photos.exemple.fr", "https://photos.example.com")}}" },
      "ports": { "postgres": 22832, "valkey": 22833, "ml": 22834 },
      "limits": { "cpuPercent": 25, "playbackPercent": 60, "minFreeMb": 1536, "minCommitMb": 2048, "minDiskMb": 5120, "maxHeavyMb": 4096, "window": null },
      "startup": { "startServer": true },
      "ml": { "enabled": true, "idleMinutes": 5 },
      "backup": { "daily": true, "time": "03:30", "keep": 7, "folder": null },
      "copy": { "daily": false, "folder": null },
      "store": { "folder": null, "id": "", "returning": false, "cacheMb": 5120, "settleSeconds": 120, "keepMinutes": 60 },
      "update": { "check": true, "feed": "" }
    }
    """);

  /// <summary>Everything that was asked other than reading.</summary>
  public List<string> Orders { get; } = [];

  /// <summary>Refusal to give to a command.</summary>
  public Dictionary<string, string> Refusals { get; } = [];

  /// <summary>False: nobody answers, as if the host were closed.</summary>
  public bool Alive { get; set; } = true;

  public FakeHost()
  {
    foreach (var component in Measures["components"]!.AsArray()) Status["components"]!.AsArray().Add(Named(component!.DeepClone().AsObject()));
  }

  /// <summary>Gives a service the name it has in the language of the test.</summary>
  static JsonObject Named(JsonObject component)
  {
    component["label"] = (string)component["name"]! switch
    {
      "postgres" => Say("Base de données", "Database"),
      "valkey" => Say("File des tâches", "Job queue"),
      "api" => "Immich",
      "microservices" => Say("Traitements", "Background work"),
      _ => Say("IA", "AI"),
    };
    return component;
  }

  public Task<JsonElement> Ask(object request)
  {
    if (!Alive) throw new IOException("The host does not answer.");
    var asked = JsonSerializer.SerializeToNode(request, PipeHost.Json)!.AsObject();
    var command = (string)asked["cmd"]!;
    if (Refusals.TryGetValue(command, out var refusal)) throw new RefusedException(refusal);
    return Task.FromResult(JsonSerializer.SerializeToElement(Answer(command, asked), PipeHost.Json));
  }

  object? Answer(string command, JsonObject asked) => command switch
  {
    "status" => Status,
    "settings" => Settings,
    "history" => History((long)asked["after"]!),
    "logs" => Enumerable.Range(1, 60).Select(line => $"{Now} [Immich {asked["name"]}] {Say($"ligne d'essai numéro {line}", $"sample line number {line}")}"),
    "autostart" when !asked.ContainsKey("enabled") => true,
    "backups" => Backups(),
    "versions" => new { current = Installed, previous = "4.0.1.6" },
    "store" => Store(asked),
    _ => Obey(command, asked),
  };

  /// <summary>Folder that already holds a library.</summary>
  public string? Occupied { get; set; }

  /// Like `set_store` in `host/src/stack/storage.rs`.
  object Store(JsonObject asked)
  {
    Obey("store", asked);
    var folder = (string)asked["folder"]!;
    if (folder == Occupied && (bool?)asked["adopt"] != true) return new { occupied = folder };
    Status["store"]!["folder"] = folder;
    return new { folder };
  }

  object? Obey(string command, JsonObject asked)
  {
    Orders.Add(asked.ToJsonString(PipeHost.Json));
    if (command == "save") Change(asked["settings"]!);
    return command switch
    {
      "autostart" => (bool)asked["enabled"]!,
      "password" => "camille@exemple.fr",
      _ => null,
    };
  }

  /// <summary>Changes settings, at the request of the panel or without it, as a restore would.</summary>
  public void Change(JsonNode settings)
  {
    Settings = (JsonObject)Merge(Settings, settings)!;
    Status["settingsChanges"] = (int)Status["settingsChanges"]! + 1;
    // Like the host: the chosen language can be read at once in the status.
    if (Settings["language"] is { } language) Status["language"] = language.DeepClone();
  }

  /// <summary>Same rule as `merge` in `host/src/pipe.rs`: what is not given does not change.</summary>
  static JsonNode? Merge(JsonNode? before, JsonNode? change) => (before, change) switch
  {
    (JsonObject known, JsonObject given) => new JsonObject(
      known.Select(pair => pair.Key).Union(given.Select(pair => pair.Key))
        .Select(name => KeyValuePair.Create(name, given.ContainsKey(name) ? Merge(known[name], given[name]) : known[name]?.DeepClone()))),
    _ => change?.DeepClone(),
  };

  object[] History(long after) =>
  [..
    from line in Measures["history"]!.AsArray()
    let time = end + (long)line![0]!
    where time > after
    select new { time, cpu = (double)line[1]!, ownCpu = (double)line[2]!, ownMb = (double)line[3]!, freeMb = (double)line[4]! },
  ];

  static object Backups() => new
  {
    folder = Say(@"C:\Photothèque Immich\backups", @"C:\Immich library\backups"),
    items = new[]
    {
      new { name = "c", size = 48_200_000L, created = Now, reason = "manual", version = Installed },
      new { name = "b", size = 47_900_000L, created = DateTime.Today.AddHours(-20.5).ToString("yyyy-MM-dd HH:mm:ss"), reason = "daily", version = "4.0.1.6" },
      new { name = "a", size = 41_300_000L, created = "2025-05-01 14:02:10", reason = "safety", version = "4.0.1-1" },
    },
  };

  static JsonObject Parse(string text) => JsonNode.Parse(text)!.AsObject();
}
