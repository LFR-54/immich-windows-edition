using System.IO;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace WindowsEdition.Panel;

/// <summary>Version publiée : ce que dit <c>latest.json</c>, posé à côté de son installateur.</summary>
public sealed record Release(string Version, string Notes, string File, long Size, string Sha256)
{
  /// <summary>Compare deux versions <c>4.0.1.2</c> nombre par nombre.</summary>
  public bool IsNewerThan(string version)
  {
    var (mine, other) = (Numbers(Version), Numbers(version));
    var same = mine.Zip(other).TakeWhile(pair => pair.First == pair.Second).Count();
    return same < Math.Min(mine.Length, other.Length) ? mine[same] > other[same] : mine.Length > other.Length;
  }

  static int[] Numbers(string version) => [.. Regex.Matches(version, @"\d+").Select(match => int.Parse(match.Value))];
}

/// <summary>
/// Endroit où paraissent les nouvelles versions : une adresse <c>https</c> ou un dossier. Il n'a pas à être sûr, car rien
/// n'est lu ni lancé sans la signature de l'éditeur, dont <paramref name="publisher"/> est la clé publique.
/// </summary>
public sealed class Feed(string place, string publisher)
{
  const string Description = "latest.json";

  /// Tailles au-delà desquelles ces fichiers ne sont pas ce qu'ils prétendent : rien n'est encore vérifié à ce moment-là.
  const int LongestDescription = 64 << 10, SignatureSize = 64;

  /// Au-delà, un serveur muet est abandonné.
  static readonly TimeSpan Patience = TimeSpan.FromSeconds(30);

  static readonly HttpClient Client = new() { Timeout = Patience };

  /// <summary>Endroit choisi dans les réglages, sinon celui de l'éditeur ; vide s'il n'y en a aucun.</summary>
  public static string Choose(string chosen) => chosen.Length > 0 ? chosen : Product.Feed;

  /// <summary>Dernière version publiée.</summary>
  public async Task<Release> Read(CancellationToken cancel = default)
  {
    var description = await ReadAll(Description, LongestDescription, cancel);
    var signature = await ReadAll($"{Description}.sig", SignatureSize, cancel);
    using var key = ECDsa.Create();
    key.ImportSubjectPublicKeyInfo(Convert.FromBase64String(publisher), out _);
    if (!key.VerifyData(description, signature, HashAlgorithmName.SHA256))
    {
      throw new RefusedException(Say($"Cette source n'est pas signée par l'éditeur d'{Product.Name}", $"This source is not signed by the publisher of {Product.Name}"));
    }
    return JsonSerializer.Deserialize<Release>(description, PipeHost.Json) ?? throw new IOException(Say($"« {Description} » est vide", $"“{Description}” is empty"));
  }

  /// <summary>
  /// Copie l'installateur dans un dossier neuf de <paramref name="folder"/>, vérifie que c'est bien celui décrit, et rend
  /// son chemin. En cas d'échec ou d'abandon, rien ne reste.
  /// </summary>
  public async Task<string> Fetch(Release release, string folder, Action<long> progress, CancellationToken cancel)
  {
    // Neuf à chaque fois : le téléchargement qu'on vient d'abandonner n'a peut-être pas encore refermé son fichier.
    folder = Directory.CreateDirectory(Path.Combine(folder, Path.GetRandomFileName())).FullName;
    var target = Path.Combine(folder, Path.GetFileName(release.File));
    var whole = false;
    try
    {
      await using (var copy = new FileStream(target, FileMode.CreateNew)) whole = await Copy(release, copy, progress, cancel);
    }
    finally
    {
      if (!whole) Directory.Delete(folder, true);
    }
    return whole ? target : throw new RefusedException(Say("L'installateur reçu n'est pas celui annoncé", "The installer received is not the one announced"));
  }

  /// <summary>Rend vrai si tout est arrivé intact.</summary>
  async Task<bool> Copy(Release release, Stream copy, Action<long> progress, CancellationToken cancel)
  {
    using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
    await using var source = await Open(release.File, cancel);
    var (buffer, done) = (new byte[256 << 10], 0L);
    while (done <= release.Size && await Next(source, buffer, cancel) is > 0 and var count)
    {
      hash.AppendData(buffer, 0, count);
      await copy.WriteAsync(buffer.AsMemory(0, count), cancel);
      progress(done += count);
    }
    return done == release.Size && Convert.ToHexString(hash.GetHashAndReset()).Equals(release.Sha256, StringComparison.OrdinalIgnoreCase);
  }

  async Task<byte[]> ReadAll(string name, int limit, CancellationToken cancel)
  {
    await using var source = await Open(name, cancel);
    var (content, count) = (new byte[limit + 1], 0);
    while (count <= limit && await Next(source, content.AsMemory(count), cancel) is > 0 and var more) count += more;
    return count <= limit ? content[..count] : throw new RefusedException(Say($"« {name} » est trop long pour être vrai", $"“{name}” is too long to be genuine"));
  }

  /// <summary>Lit la suite, sans attendre indéfiniment un serveur devenu muet.</summary>
  static async Task<int> Next(Stream source, Memory<byte> buffer, CancellationToken cancel)
  {
    using var alive = CancellationTokenSource.CreateLinkedTokenSource(cancel);
    alive.CancelAfter(Patience);
    try
    {
      return await source.ReadAsync(buffer, alive.Token);
    }
    catch (OperationCanceledException) when (!cancel.IsCancellationRequested)
    {
      throw new IOException(Say("Plus rien n'arrive : réessayez plus tard", "Nothing arrives any more: try again later"));
    }
  }

  /// <summary>Ouvre un fichier posé là, et seulement là : un chemin ou une autre adresse n'y mènent pas.</summary>
  async Task<Stream> Open(string name, CancellationToken cancel)
  {
    name = Path.GetFileName(name);
    var local = Path.IsPathFullyQualified(place);
    if (!local && !place.StartsWith("https://", StringComparison.OrdinalIgnoreCase))
    {
      throw new RefusedException(Say("Donnez un dossier, ou une adresse qui commence par https://", "Enter a folder, or an address that starts with https://"));
    }
    try
    {
      // Le dossier d'une machine éteinte met longtemps à le dire : la fenêtre ne l'attend pas.
      if (local) return await Task.Run(() => File.OpenRead(Path.Combine(place, name)), cancel).WaitAsync(cancel);
      var answer = await Client.GetAsync($"{place.TrimEnd('/')}/{Uri.EscapeDataString(name)}", HttpCompletionOption.ResponseHeadersRead, cancel);
      return await answer.EnsureSuccessStatusCode().Content.ReadAsStreamAsync(cancel);
    }
    catch (Exception error) when (!cancel.IsCancellationRequested)
    {
      throw new IOException(Say($"« {name} » est introuvable à cet endroit", $"“{name}” cannot be found there"), error);
    }
  }
}
