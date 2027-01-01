using System.Diagnostics;
using System.IO;
using System.Text;

namespace WindowsEdition.Panel;

/// <summary>Identity of the product: what has to change here to rename it, along with <c>host/src/product.rs</c>.</summary>
public static class Product
{
  public const string Name = "Immich Windows Edition";

  /// <summary>File of the program, next to the folder of the panel.</summary>
  public const string Program = "ImmichWindowsEdition.exe";

  /// <summary>
  /// Where new versions appear: the latest one on the "Releases" page of the project on GitHub. If empty, the panel looks
  /// for nothing. The <c>update.feed</c> setting replaces it with another address or a folder.
  /// </summary>
  public const string Feed = "https://github.com/LFR-54/immich-windows-edition/releases/latest/download";

  /// <summary>
  /// Public key of the publisher, who signs each version with <c>installer/publish.mjs</c>. Anyone who publishes their own
  /// versions puts theirs here.
  /// </summary>
  public const string PublisherKey =
    "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEVs46/r/X6NWMhqgaMSi1glEz3X4mtoLbYr1hSOjGivYEoO9FztJyNqj3AkRrMnpgqmh2gwt1wRAmNKvTFe5JaA==";
}

/// <summary>Installation driven by this panel: its program, its data and its command pipe.</summary>
public sealed record Place(string Root, string Data, string Instance)
{
  public string Program => Path.Combine(Root, Product.Program);

  /// <summary>Folder of the program: the one that holds the folder of the panel.</summary>
  public static string Above => Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, ".."));

  /// <summary>Reads the options given by the icon; returns <c>null</c> if the panel was opened without them.</summary>
  public static Place? From(string[] args)
  {
    var options = args.Chunk(2).Where(pair => pair.Length == 2).ToLookup(pair => pair[0], pair => pair[1]);
    var (data, instance) = (options["--data"].FirstOrDefault(), options["--instance"].FirstOrDefault());
    return data is null || instance is null ? null : new Place(Above, data, instance);
  }

  public string Folder(string name) => Path.Combine(Data, name);

  /// <summary>Starts the host again; it does not have to open a panel, since this one is there.</summary>
  public void Launch() => Start(Program, "--background", "--data", Data);

  public static void Start(string program, params string[] args) =>
    Process.Start(new ProcessStartInfo(program, args) { UseShellExecute = false })?.Dispose();

  /// <summary>Runs a command of the host and waits for its end.</summary>
  /// <exception cref="RefusedException">It failed; the message comes from it.</exception>
  public async Task Run(string command)
  {
    var start = new ProcessStartInfo(Program, [command, "--data", Data])
    {
      UseShellExecute = false,
      CreateNoWindow = true,
      RedirectStandardOutput = true,
      RedirectStandardError = true,
      StandardErrorEncoding = Encoding.UTF8,
    };
    using var process = Process.Start(start) ?? throw new IOException(Say($"{Program} ne se lance pas.", $"{Program} does not start."));
    var (output, error) = (process.StandardOutput.ReadToEndAsync(), process.StandardError.ReadToEndAsync());
    await Task.WhenAll(output, error, process.WaitForExitAsync());
    if (process.ExitCode != 0) throw new RefusedException(Format.Sentence((await error).Trim()));
  }

  /// <summary>Opens an address, a file or a folder with the user's usual program.</summary>
  public static void Open(string target) => Process.Start(new ProcessStartInfo(target) { UseShellExecute = true })?.Dispose();
}
