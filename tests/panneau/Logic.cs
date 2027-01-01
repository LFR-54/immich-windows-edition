using System.IO;
using System.IO.Pipes;
using System.Runtime.CompilerServices;
using System.Security.AccessControl;
using System.Security.Cryptography;
using System.Security.Principal;
using System.Text.Json;
using WindowsEdition.Panel;
using static PanneauEssai.Program;
using static WindowsEdition.Panel.Speech;

namespace PanneauEssai;

/// <summary>Ce qui s'essaie sans fenêtre : textes, versions, signatures, canal de commande.</summary>
static class Logic
{
  public static async Task Run()
  {
    var tongue = Speech.Now.Tongue;
    // Les deux langues, quelle que soit celle de l'essai.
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
    // L'espace des milliers est insécable et étroite.
    static string Plain(string text) => text.Replace('\u202f', ' ').Replace('\u00a0', ' ');
    string[] sizes = [Format.Size(0), Format.Size(999), Format.Size(1000), Format.Size(1.2 * (1 << 30)), Format.Size(12.0 * (1L << 30)), Format.Megabytes(0.2)];
    Check("tailles", sizes is ["0 octets", "999 octets", "1 Ko", "1,2 Go", "12 Go", "0 Mo"], string.Join(" | ", sizes));
    string[] counts = [Format.Count(0, "fichier"), Format.Count(1, "fichier"), Plain(Format.Count(12806, "fichier"))];
    Check("singulier et pluriel", counts is ["0 fichier", "1 fichier", "12 806 fichiers"], string.Join(" | ", counts));
    string[] days = [Format.Day(DateTime.Now), Format.Day(DateTime.Now.AddDays(-1)), Format.Day(new(2025, 5, 1)), Format.Date(new(2025, 5, 12, 3, 30, 0))];
    Check("dates", days is ["aujourd'hui", "hier", "1er mai 2025", "le 12 mai 2025 à 03:30"], string.Join(" | ", days));
    Check("heures", Format.Minutes("03:30") == 210 && Format.Clock(210) == "03:30" && Format.Parse("2026-01-05 03:30:00") == new DateTime(2026, 1, 5, 3, 30, 0));
    Check("phrases", (Format.Sentence("le port est pris"), Format.Sentence("Prêt !"), Format.Sentence("")) == ("Le port est pris.", "Prêt !", ""));
  }

  static void EnglishTexts()
  {
    string[] sizes = [Format.Size(0), Format.Size(999), Format.Size(1000), Format.Size(1.2 * (1 << 30)), Format.Megabytes(0.2), Format.Percent(17.5), Format.Percent(2.5)];
    Check("anglais : tailles et parts", sizes is ["0 bytes", "999 bytes", "1 KB", "1.2 GB", "0 MB", "18%", "2.5%"], string.Join(" | ", sizes));
    string[] counts = [Format.Count(0, "file"), Format.Count(1, "file"), Format.Count(12806, "file")];
    Check("anglais : singulier et pluriel", counts is ["0 files", "1 file", "12,806 files"], string.Join(" | ", counts));
    string[] days = [Format.Day(DateTime.Now), Format.Day(DateTime.Now.AddDays(-1)), Format.Day(new(2025, 5, 1)), Format.Date(new(2025, 5, 12, 3, 30, 0))];
    Check("anglais : dates", days is ["today", "yesterday", "May 1, 2025", "May 12, 2025 at 03:30"], string.Join(" | ", days));
    Check("langue donnée par l'icône, dans n'importe quelle casse", (Speech.Parse("fr"), Speech.Parse("EN")) == (Tongue.Fr, Tongue.En));
  }

  /// <summary>Les notes suivent la version que l'on construit, et vont de la plus récente à la plus ancienne.</summary>
  static void Notes()
  {
    var built = File.ReadAllText(Path.Combine(Path.GetDirectoryName(Here())!, "..", "..", "installer", "release.txt")).Trim();
    var all = Releases.All;
    Check("notes de version : la première est celle que l'on construit", all[0].Version == built, $"{all[0].Version}, release.txt dit {built}");
    var ordered = all.Zip(all.Skip(1)).All(pair => new Release(pair.First.Version, "", "", 0, "").IsNewerThan(pair.Second.Version) && pair.First.Date >= pair.Second.Date);
    Check("notes de version : de la plus récente à la plus ancienne", ordered);
  }

  static string Here([CallerFilePath] string path = "") => path;

  static void Versions()
  {
    static bool Newer(string version, string than) => new Release(version, "", "", 0, "").IsNewerThan(than);
    Check("version plus récente reconnue", Newer("4.0.10.1", "4.0.9.3") && Newer("4.0.1.6", "4.0.1-5") && Newer("4.0.1.10", "4.0.1.9") && Newer("4.1.0.1", "4.0.9.9") && Newer("4.0.1.1", "dev"));
    Check("version égale ou plus ancienne écartée", !Newer("4.0.1.6", "4.0.1.6") && !Newer("4.0.1.6", "4.0.1-6") && !Newer("4.0.1-5", "4.0.1.6") && !Newer("3.9.9.9", "4.0.0.1"));
    Check("numéros : ancienne écriture et version d'Immich", Format.Release("4.0.1-5") == "4.0.1.5" && Format.Immich("4.0.1.6") == "4.0.1" && Format.Immich("4.0.1-5") == "4.0.1" && Format.Immich("dev") == "dev");
  }

  static async Task Updates()
  {
    var folder = Directory.CreateTempSubdirectory("iwe-panneau-").FullName;
    var workshop = Path.Combine(folder, "atelier");
    using var key = ECDsa.Create(ECCurve.NamedCurves.nistP256);
    using var stranger = ECDsa.Create(ECCurve.NamedCurves.nistP256);
    const string file = "Immich-Windows-Edition-9.9.9.1-x64.exe";
    var installer = RandomNumberGenerator.GetBytes(700_000);
    // Le chemin est un piège : seul le nom du fichier doit compter.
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
        return "accepté";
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
      Check("mise à jour : description signée lue", release == described);
      var received = 0L;
      var path = await feed.Fetch(release, workshop, done => received = done, default);
      var intact = File.ReadAllBytes(path).AsSpan().SequenceEqual(installer);
      var second = await feed.Fetch(release, workshop, _ => { }, default);
      Check("mise à jour : installateur copié là où il faut, intact", path.StartsWith(workshop) && Path.GetFileName(path) == file && intact && received == installer.Length);
      Check("mise à jour : deux téléchargements ne se gênent pas", second != path && File.Exists(path) && File.Exists(second));
      Directory.Delete(workshop, true);

      var cancelled = await Fault(() => feed.Fetch(release, workshop, _ => { }, new CancellationToken(true)));
      Check("mise à jour : un abandon ne laisse rien", cancelled != "accepté" && Left() == 0, cancelled);
      File.WriteAllBytes(Path.Combine(folder, file), [.. installer[..^1], (byte)(installer[^1] ^ 1)]);
      var altered = await Fault(() => feed.Fetch(release, workshop, _ => { }, default));
      Check("mise à jour : installateur modifié d'un bit, refusé et effacé", altered.Contains(Say("n'est pas celui annoncé", "not the one announced")) && Left() == 0, altered);
      File.WriteAllBytes(Path.Combine(folder, file), [.. installer, 0]);
      var longer = await Fault(() => feed.Fetch(release, workshop, _ => { }, default));
      Check("mise à jour : installateur trop long, refusé et effacé", longer.Contains(Say("n'est pas celui annoncé", "not the one announced")) && Left() == 0);

      Publish([.. description, (byte)' '], key);
      Check("mise à jour : description retouchée refusée", (await Fault(() => feed.Read())).Contains(Say("signée", "signed")));
      Publish(description, stranger);
      Check("mise à jour : signature d'un autre refusée", (await Fault(() => feed.Read())).Contains(Say("signée", "signed")));
      Publish(new byte[1 << 20], key);
      Check("mise à jour : description démesurée refusée", (await Fault(() => feed.Read())).Contains(Say("trop long", "too long")));
      File.Delete(Path.Combine(folder, "latest.json"));
      var absent = await Fault(() => feed.Read());
      Check("mise à jour : endroit vide", absent.Contains(Say("introuvable", "cannot be found")), absent);
      var plain = await Fault(() => new Feed("http://127.0.0.1", "").Read());
      Check("mise à jour : adresse sans chiffrement refusée", plain.Contains("https://"), plain);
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
      var name = $"vitrine-essai-{Guid.NewGuid():N}";
      await using var server = Serve(name);
      var serving = Task.Run(async () =>
      {
        await server.WaitForConnectionAsync();
        using var reader = new StreamReader(server, leaveOpen: true);
        var request = await reader.ReadLineAsync();
        if (answer is not null)
        {
          await server.WriteAsync(System.Text.Encoding.UTF8.GetBytes(answer + "\n"));
          // Se déconnecter plus tôt effacerait ce qui n'a pas encore été lu.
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
    Check("canal : demande et réponse", good == """{"cmd":"status","cpuPercent":5} → {"été":1}""", good);
    var refused = await Exchange("""{"ok":false,"error":"Le port 2283 est déjà pris."}""");
    Check("canal : un refus garde son texte", refused == "RefusedException : Le port 2283 est déjà pris.", refused);
    var cut = await Exchange(null);
    Check("canal : l'hôte s'arrête pendant l'échange", cut.StartsWith("IOException"), cut);
    var start = Environment.TickCount64;
    var nobody = "";
    try
    {
      await new PipeHost($"vitrine-essai-{Guid.NewGuid():N}").Ask(new { cmd = "status" });
    }
    catch (IOException error)
    {
      nobody = error.Message;
    }
    Check("canal : personne ne répond", nobody.Length > 0 && Environment.TickCount64 - start < 3000, $"{nobody} ({Environment.TickCount64 - start} ms)");
  }

  /// <summary>Canal au nom de l'utilisateur, comme celui de l'hôte : le panneau vérifie à qui il parle.</summary>
  static NamedPipeServerStream Serve(string name)
  {
    using var identity = WindowsIdentity.GetCurrent();
    var security = new PipeSecurity();
    security.SetOwner(identity.User!);
    security.AddAccessRule(new PipeAccessRule(identity.User!, PipeAccessRights.FullControl, AccessControlType.Allow));
    return NamedPipeServerStreamAcl.Create(name, PipeDirection.InOut, 1, PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 0, 0, security);
  }
}
