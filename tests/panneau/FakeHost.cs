using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;
using WindowsEdition.Panel;
using static WindowsEdition.Panel.Speech;

namespace PanneauEssai;

/// <summary>Répond au panneau comme le ferait l'hôte, avec une photothèque inventée.</summary>
sealed class FakeHost : IHost
{
  /// <summary>Version installée, celle que décrivent les notes les plus récentes.</summary>
  public static readonly string Installed = Releases.All[0].Version;

  static readonly string Now = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss");

  /// Mêmes noms et mêmes formes que `host/src/status.rs`.
  public JsonObject Status { get; } = Parse($$"""
    {
      "phase": "running", "message": "", "language": "{{(Speech.Now.Tongue == Tongue.Fr ? "fr" : "en")}}", "url": "http://localhost:2283", "publicUrl": "{{Say("https://photos.exemple.fr", "https://photos.example.com")}}",
      "addresses": ["http://192.168.1.20:2283"], "lanBlocked": false, "version": "{{Installed}}", "hostVersion": "0.1.0",
      "startedAt": "{{Now}}", "paused": null, "pausedUntil": null, "restartNeeded": false, "settingsChanges": 1,
      "machine": { "totalMb": 16383, "freeMb": 6120, "cpuPercent": 31.4 },
      "disks": [{ "name": "A:", "freeMb": 21504, "totalMb": 102400 }, { "name": "C:", "freeMb": 65536, "totalMb": 256000 }],
      "components": [
        { "name": "postgres", "label": "{{Say("Base de données", "Database")}}", "running": true, "processes": 9, "privateMb": 212, "cpuPercent": 0.8 },
        { "name": "valkey", "label": "{{Say("File des tâches", "Job queue")}}", "running": true, "processes": 1, "privateMb": 14, "cpuPercent": 0.1 },
        { "name": "api", "label": "Immich", "running": true, "processes": 1, "privateMb": 318, "cpuPercent": 1.2 },
        { "name": "microservices", "label": "{{Say("Traitements", "Background work")}}", "running": true, "processes": 3, "privateMb": 604, "cpuPercent": 17.5 },
        { "name": "ml", "label": "{{Say("IA", "AI")}}", "running": false, "processes": 0, "privateMb": 0, "cpuPercent": 0 }
      ],
      "queues": { "active": 4, "waiting": 12806, "failed": 3 },
      "backup": { "running": false, "last": "{{Now}}", "error": null },
      "copy": { "running": false, "last": "{{Now}}", "files": 124, "bytes": 3435973836, "error": null }, "available": null,
      "setupNeeded": false, "blockedRestore": null, "mlProblem": null, "mlRuntimeMissing": false, "notice": null
    }
    """);

  /// Mêmes noms et mêmes formes que `host/src/settings.rs`.
  public JsonObject Settings { get; private set; } = Parse($$"""
    {
      "web": { "port": 2283, "lan": true, "checkFirewall": true, "publicUrl": "{{Say("https://photos.exemple.fr", "https://photos.example.com")}}" },
      "ports": { "postgres": 22832, "valkey": 22833, "ml": 22834 },
      "limits": { "cpuPercent": 25, "playbackPercent": 60, "minFreeMb": 1536, "minCommitMb": 2048, "minDiskMb": 5120, "maxHeavyMb": 4096, "window": null },
      "startup": { "startServer": true },
      "ml": { "enabled": true, "idleMinutes": 5 },
      "backup": { "daily": true, "time": "03:30", "keep": 7, "folder": null },
      "copy": { "daily": false, "folder": null },
      "update": { "check": true, "feed": "" }
    }
    """);

  /// <summary>Tout ce qui a été demandé d'autre que de lire.</summary>
  public List<string> Orders { get; } = [];

  /// <summary>Refus à opposer à une commande.</summary>
  public Dictionary<string, string> Refusals { get; } = [];

  /// <summary>Faux : personne ne répond, comme si l'hôte était fermé.</summary>
  public bool Alive { get; set; } = true;

  public Task<JsonElement> Ask(object request)
  {
    if (!Alive) throw new IOException("L'hôte ne répond pas.");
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
    "versions" => new { current = Installed, previous = "4.0.1-2" },
    _ => Obey(command, asked),
  };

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

  /// <summary>Change des réglages, à la demande du panneau ou sans lui, comme le ferait une restauration.</summary>
  public void Change(JsonNode settings)
  {
    Settings = (JsonObject)Merge(Settings, settings)!;
    Status["settingsChanges"] = (int)Status["settingsChanges"]! + 1;
    // Comme l'hôte : la langue choisie se lit aussitôt dans l'état.
    if (Settings["language"] is { } language) Status["language"] = language.DeepClone();
  }

  /// <summary>Même règle que `merge` de `host/src/pipe.rs` : ce qui n'est pas donné ne change pas.</summary>
  static JsonNode? Merge(JsonNode? before, JsonNode? change) => (before, change) switch
  {
    (JsonObject known, JsonObject given) => new JsonObject(
      known.Select(pair => pair.Key).Union(given.Select(pair => pair.Key))
        .Select(name => KeyValuePair.Create(name, given.ContainsKey(name) ? Merge(known[name], given[name]) : known[name]?.DeepClone()))),
    _ => change?.DeepClone(),
  };

  static object[] History(long after)
  {
    var random = new Random(4);
    var start = DateTimeOffset.Now.AddMinutes(-10).ToUnixTimeMilliseconds();
    double Wave(int index, double low, double high) => low + (high - low) * (0.5 + 0.5 * Math.Sin(index / 24.0)) + random.NextDouble() * 3;
    return [.. Enumerable.Range(0, 300)
      // Une interruption, comme après une mise en veille : la courbe doit s'arrêter, pas inventer.
      .Where(index => index is < 90 or > 110)
      .Select(index => new { time = start + index * 2000L, cpu = Wave(index, 24, 52), ownCpu = Wave(index, 4, 22), ownMb = Wave(index, 900, 1400), freeMb = Wave(index, 5200, 6900) })
      .Where(sample => sample.time > after)];
  }

  static object Backups() => new
  {
    folder = Say(@"C:\Photothèque Immich\backups", @"C:\Immich library\backups"),
    items = new[]
    {
      new { name = "c", size = 48_200_000L, created = Now, reason = "manual", version = Installed },
      new { name = "b", size = 47_900_000L, created = DateTime.Today.AddHours(-20.5).ToString("yyyy-MM-dd HH:mm:ss"), reason = "daily", version = "4.0.1-2" },
      new { name = "a", size = 41_300_000L, created = "2025-05-01 14:02:10", reason = "safety", version = "4.0.1-1" },
    },
  };

  static JsonObject Parse(string text) => JsonNode.Parse(text)!.AsObject();
}
