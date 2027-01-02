using System.IO;
using System.IO.Pipes;
using System.Runtime.CompilerServices;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text.Json;
using WindowsEdition.Panel;
using static PanelTest.Program;
using static WindowsEdition.Panel.Speech;

namespace PanelTest;

/// <summary>What can be tested without a window: texts, versions, signatures, command pipe.</summary>
static class Logic
{
  public static async Task Run()
  {
    var tongue = Speech.Now.Tongue;
    // Both languages, whatever that of the test.
    Use(Tongue.Fr);
    Texts();
    Use(Tongue.En);
    EnglishTexts();
    Use(tongue);
    Versions();
    Notes();
    await Updates();
    await Channel();
  }

  static void Texts()
  {
    // The thousands separator is a narrow no-break space.
    static string Plain(string text) => text.Replace('\u202f', ' ').Replace('\u00a0', ' ');
    string[] sizes = [Format.Size(0), Format.Size(999), Format.Size(1000), Format.Size(1.2 * (1 << 30)), Format.Size(12.0 * (1L << 30)), Format.Megabytes(0.2)];
    Check("French: sizes", sizes is ["0 octets", "999 octets", "1 Ko", "1,2 Go", "12 Go", "0 Mo"], string.Join(" | ", sizes));
    string[] counts = [Format.Count(0, "fichier"), Format.Count(1, "fichier"), Plain(Format.Count(12806, "fichier"))];
    Check("French: singular and plural", counts is ["0 fichier", "1 fichier", "12 806 fichiers"], string.Join(" | ", counts));
    string[] days = [Format.Day(DateTime.Now), Format.Day(DateTime.Now.AddDays(-1)), Format.Day(new(2025, 5, 1)), Format.Date(new(2025, 5, 12, 3, 30, 0))];
    Check("French: dates", days is ["aujourd'hui", "hier", "1er mai 2025", "le 12 mai 2025 à 03:30"], string.Join(" | ", days));
    Check("times", Format.Minutes("03:30") == 210 && Format.Clock(210) == "03:30" && Format.Parse("2026-01-05 03:30:00") == new DateTime(2026, 1, 5, 3, 30, 0));
    string[] lengths = [Format.Duration(0.04), Format.Duration(3.96), Format.Duration(12.4), Format.Duration(59.7), Format.Duration(125)];
    Check("French: lengths of time", lengths is ["0,0 s", "4,0 s", "12 s", "1 min 0 s", "2 min 5 s"], string.Join(" | ", lengths));
    Check("French: sentences", (Format.Sentence("le port est pris"), Format.Sentence("Prêt !"), Format.Sentence("")) == ("Le port est pris.", "Prêt !", ""));
  }

  static void EnglishTexts()
  {
    string[] sizes = [Format.Size(0), Format.Size(999), Format.Size(1000), Format.Size(1.2 * (1 << 30)), Format.Megabytes(0.2), Format.Percent(17.5), Format.Percent(2.5)];
    Check("English: sizes and shares", sizes is ["0 bytes", "999 bytes", "1 KB", "1.2 GB", "0 MB", "18%", "2.5%"], string.Join(" | ", sizes));
    string[] counts = [Format.Count(0, "file"), Format.Count(1, "file"), Format.Count(12806, "file")];
    Check("English: singular and plural", counts is ["0 files", "1 file", "12,806 files"], string.Join(" | ", counts));
    string[] days = [Format.Day(DateTime.Now), Format.Day(DateTime.Now.AddDays(-1)), Format.Day(new(2025, 5, 1)), Format.Date(new(2025, 5, 12, 3, 30, 0))];
    Check("English: dates", days is ["today", "yesterday", "May 1, 2025", "May 12, 2025 at 03:30"], string.Join(" | ", days));
    Check("language given by the icon, in any letter case", (Speech.Parse("fr"), Speech.Parse("EN")) == (Tongue.Fr, Tongue.En));
  }

  /// <summary>The notes follow the version being built, and go from the most recent to the oldest.</summary>
  static void Notes()
  {
    var built = File.ReadAllText(Path.Combine(Path.GetDirectoryName(Here())!, "..", "..", "installer", "release.txt")).Trim();
    Check("release notes: the first one is the version being built", Releases.Edition[0].Version == built, $"{Releases.Edition[0].Version}, release.txt says {built}");
    Check("release notes: those of Immich start with the version it contains", Releases.Immich[0].Version == Format.Immich(built), Releases.Immich[0].Version);
    foreach (var channel in Enum.GetValues<WindowsEdition.Panel.Channel>())
    {
      var all = Releases.Of(channel);
      var ordered = all.Zip(all.Skip(1)).All(pair => new Release(pair.First.Version, "", "", 0, "").IsNewerThan(pair.Second.Version) && pair.First.Date >= pair.Second.Date);
      Check($"release notes, {channel}: from the most recent to the oldest", ordered);
      Check($"release notes, {channel}: no line twice", all.SelectMany(notes => notes.Changes).Select(change => change.Text).ToList() is var lines && lines.Distinct().Count() == lines.Count);
    }
    string[] pages = [Releases.Site(WindowsEdition.Panel.Channel.Immich, "4.0.0"), Releases.Site(WindowsEdition.Panel.Channel.Edition, "4.0.1.1"), Releases.Site(WindowsEdition.Panel.Channel.Edition, "4.0.1-5")];
    Check("release notes: page of a version", pages[0].EndsWith("immich/releases/tag/v4.0.0") && pages[1].EndsWith("immich-windows-edition/releases/tag/4.0.1.1") && pages[2].EndsWith("immich-windows-edition/releases"), string.Join(" ", pages));
  }

  static string Here([CallerFilePath] string path = "") => path;

  static void Versions()
  {
    static bool Newer(string version, string than) => new Release(version, "", "", 0, "").IsNewerThan(than);
    Check("more recent version recognized", Newer("4.0.10.1", "4.0.9.3") && Newer("4.0.1.2", "4.0.1.1") && Newer("4.0.1.10", "4.0.1.9") && Newer("4.1.0.1", "4.0.9.9") && Newer("4.0.1.1", "dev"));
    Check("equal or older version set aside", !Newer("4.0.1.1", "4.0.1.1") && !Newer("4.0.1.1", "4.0.1.2") && !Newer("3.9.9.9", "4.0.0.1"));
    Check("the count started again at 4.0.1.1", Newer("4.0.1.6", "4.0.1-5") && Newer("4.0.1.1", "4.0.1.6") && Newer("4.0.1.1", "4.0.1-5") && Newer("4.0.1.7", "4.0.1.1") && !Newer("4.0.1.6", "4.0.1.1") && !Newer("4.0.1-5", "4.0.1.6"));
    Check("Immich version inside ours", Format.Immich("4.0.1.1") == "4.0.1" && Format.Immich("4.0.1-5") == "4.0.1" && Format.Immich("dev") == "dev");
  }

  static async Task Updates()
  {
    var folder = Directory.CreateTempSubdirectory("iwe-panneau-").FullName;
    var workshop = Path.Combine(folder, "atelier");
    using var key = ECDsa.Create(ECCurve.NamedCurves.nistP256);
    using var stranger = ECDsa.Create(ECCurve.NamedCurves.nistP256);
    const string file = "Immich-Windows-Edition-9.9.9.1-x64.exe";
    var installer = RandomNumberGenerator.GetBytes(700_000);
    // The path is a trap: only the name of the file must count.
    var described = new Release("9.9.9.1", "Essai", $@"..\..\{file}", installer.Length, Convert.ToHexString(SHA256.HashData(installer)).ToLowerInvariant());
    var description = JsonSerializer.SerializeToUtf8Bytes(described, PipeHost.Json);

    void Publish(byte[] content, ECDsa signer)
    {
      File.WriteAllBytes(Path.Combine(folder, file), installer);
      File.WriteAllBytes(Path.Combine(folder, "latest.json"), content);
      File.WriteAllBytes(Path.Combine(folder, "latest.json.sig"), signer.SignData(description, HashAlgorithmName.SHA256));
    }

    async Task<string> Fault(Func<Task> action)
    {
      try
      {
        await action();
        return "accepted";
      }
      catch (Exception error)
      {
        return error is RefusedException or IOException or OperationCanceledException ? error.Message : error.ToString();
      }
    }

    int Left() => Directory.Exists(workshop) ? Directory.GetFileSystemEntries(workshop).Length : 0;

    var feed = new Feed(folder, Convert.ToBase64String(key.ExportSubjectPublicKeyInfo()));
    try
    {
      Publish(description, key);
      var release = await feed.Read();
      Check("update: signed description read", release == described);
      var received = 0L;
      var path = await feed.Fetch(release, workshop, done => received = done, default);
      var intact = File.ReadAllBytes(path).AsSpan().SequenceEqual(installer);
      var second = await feed.Fetch(release, workshop, _ => { }, default);
      Check("update: installer copied to the right place, intact", path.StartsWith(workshop) && Path.GetFileName(path) == file && intact && received == installer.Length);
      Check("update: two downloads do not get in each other's way", second != path && File.Exists(path) && File.Exists(second));
      Directory.Delete(workshop, true);

      var cancelled = await Fault(() => feed.Fetch(release, workshop, _ => { }, new CancellationToken(true)));
      Check("update: giving up leaves nothing", cancelled != "accepted" && Left() == 0, cancelled);
      File.WriteAllBytes(Path.Combine(folder, file), [.. installer[..^1], (byte)(installer[^1] ^ 1)]);
      var altered = await Fault(() => feed.Fetch(release, workshop, _ => { }, default));
      Check("update: installer changed by one bit, refused and erased", altered.Contains(Say("n'est pas celui annoncé", "not the one announced")) && Left() == 0, altered);
      File.WriteAllBytes(Path.Combine(folder, file), [.. installer, 0]);
      var longer = await Fault(() => feed.Fetch(release, workshop, _ => { }, default));
      Check("update: installer too long, refused and erased", longer.Contains(Say("n'est pas celui annoncé", "not the one announced")) && Left() == 0);

      Publish([.. description, (byte)' '], key);
      Check("update: altered description refused", (await Fault(() => feed.Read())).Contains(Say("signée", "signed")));
      Publish(description, stranger);
      Check("update: someone else's signature refused", (await Fault(() => feed.Read())).Contains(Say("signée", "signed")));
      Publish(new byte[1 << 20], key);
      Check("update: oversized description refused", (await Fault(() => feed.Read())).Contains(Say("trop long", "too long")));
      File.Delete(Path.Combine(folder, "latest.json"));
      var absent = await Fault(() => feed.Read());
      Check("update: empty place", absent.Contains(Say("introuvable", "cannot be found")), absent);
      var plain = await Fault(() => new Feed("http://127.0.0.1", "").Read());
      Check("update: unencrypted address refused", plain.Contains("https://"), plain);
    }
    finally
    {
      Directory.Delete(folder, true);
    }
  }

  static async Task Channel()
  {
    async Task<string> Exchange(string? answer)
    {
      var name = $"iwe-essai-{Guid.NewGuid():N}";
      await using var server = Serve(name);
      var serving = Task.Run(async () =>
      {
        await server.WaitForConnectionAsync();
        using var reader = new StreamReader(server, leaveOpen: true);
        var request = await reader.ReadLineAsync();
        if (answer is not null)
        {
          await server.WriteAsync(System.Text.Encoding.UTF8.GetBytes(answer + "\n"));
          // Disconnecting earlier would erase what has not been read yet.
          server.WaitForPipeDrain();
        }
        server.Disconnect();
        return request;
      });
      try
      {
        var data = await new PipeHost(name).Ask(new { cmd = "status", cpuPercent = 5 });
        return $"{await serving} → {data}";
      }
      catch (Exception error) when (error is RefusedException or IOException)
      {
        return $"{error.GetType().Name} : {error.Message}";
      }
    }

    var good = await Exchange("""{"ok":true,"data":{"été":1}}""");
    Check("pipe: request and answer", good == """{"cmd":"status","cpuPercent":5} → {"été":1}""", good);
    var refused = await Exchange("""{"ok":false,"error":"Le port 2283 est déjà pris."}""");
    Check("pipe: a refusal keeps its text", refused == "RefusedException : Le port 2283 est déjà pris.", refused);
    var cut = await Exchange(null);
    Check("pipe: the host stops during the exchange", cut.StartsWith("IOException"), cut);
    var start = Environment.TickCount64;
    var nobody = "";
    try
    {
      await new PipeHost($"iwe-essai-{Guid.NewGuid():N}").Ask(new { cmd = "status" });
    }
    catch (IOException error)
    {
      nobody = error.Message;
    }
    Check("pipe: nobody answers", nobody.Length > 0 && Environment.TickCount64 - start < 3000, $"{nobody} ({Environment.TickCount64 - start} ms)");
  }

  /// <summary>Pipe in the name of the user, like that of the host: the panel checks who it is talking to.</summary>
  static NamedPipeServerStream Serve(string name)
  {
    using var identity = WindowsIdentity.GetCurrent();
    var security = new PipeSecurity();
    security.SetOwner(identity.User!);
    security.AddAccessRule(new PipeAccessRule(identity.User!, PipeAccessRights.FullControl, AccessControlType.Allow));
    return NamedPipeServerStreamAcl.Create(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 0, 0, security);
  }
}
