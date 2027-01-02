using System.IO;
using System.Net.Http;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace WindowsEdition.Panel;

/// <summary>Published version: what <c>latest.json</c> says, placed next to its installer.</summary>
public sealed record Release(string Version, string Notes, string File, long Size, string Sha256)
{
  /// <summary>Compares two versions such as <c>4.0.1.2</c> number by number.</summary>
  public bool IsNewerThan(string version)
  {
    var (mine, other) = (Numbers(Version), Numbers(version));
    var same = mine.Zip(other).TakeWhile(pair => pair.First == pair.Second).Count();
    return same < Math.Min(mine.Count, other.Count) ? mine[same] > other[same] : mine.Count > other.Count;
  }

  /// <summary>
  /// <c>4.0.1-5</c> and <c>4.0.1.6</c> came before <c>4.0.1.1</c>, where the count started again: the same rule as
  /// <c>rank</c> in <c>host/src/former.rs</c>.
  /// </summary>
  static List<int> Numbers(string version)
  {
    List<int> numbers = [.. Regex.Matches(version, @"\d+").Select(match => int.Parse(match.Value))];
    if (numbers.Count == 4 && (version.Contains('-') || version == "4.0.1.6")) numbers.Insert(3, 0);
    return numbers;
  }
}

/// <summary>
/// Place where new versions appear: an <c>https</c> address or a folder. It does not have to be safe, because nothing
/// is read or started without the publisher's signature, whose public key is <paramref name="publisher"/>.
/// </summary>
public sealed class Feed(string place, string publisher)
{
  const string Description = "latest.json";

  /// Sizes beyond which these files are not what they claim to be: nothing has been checked yet at that point.
  const int LongestDescription = 64 << 10, SignatureSize = 64;

  /// Beyond this, a silent server is given up.
  static readonly TimeSpan Patience = TimeSpan.FromSeconds(30);

  static readonly HttpClient Client = new() { Timeout = Patience };

  /// <summary>Place chosen in the settings, otherwise the publisher's; empty if there is none.</summary>
  public static string Choose(string chosen) => chosen.Length > 0 ? chosen : Product.Feed;

  /// <summary>Last published version.</summary>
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
  /// Copies the installer to a new folder of <paramref name="folder"/>, checks that it is the one described, and returns
  /// its path. If it fails or is given up, nothing is left.
  /// </summary>
  public async Task<string> Fetch(Release release, string folder, Action<long> progress, CancellationToken cancel)
  {
    // New each time: the download just given up may not have closed its file yet.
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

  /// <summary>Returns true if everything arrived intact.</summary>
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

  /// <summary>Reads what comes next, without waiting forever for a server that has gone silent.</summary>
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

  /// <summary>Opens a file placed there, and only there: a path or another address does not lead to it.</summary>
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
      // The folder of a computer that is off takes a long time to say so: the window does not wait for it.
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
