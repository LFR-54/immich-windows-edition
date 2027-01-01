using System.Diagnostics;
using System.IO;
using System.Text;

namespace WindowsEdition.Panel;

/// <summary>Identité du produit : ce qu'il faut changer ici pour le renommer, avec <c>host/src/product.rs</c>.</summary>
public static class Product
{
  public const string Name = "Immich Windows Edition";

  /// <summary>Fichier du programme, à côté du dossier du panneau.</summary>
  public const string Program = "ImmichWindowsEdition.exe";

  /// <summary>
  /// Où paraissent les nouvelles versions : la dernière de la page « Releases » du projet sur GitHub. Vide, le panneau ne
  /// cherche rien. Le réglage <c>update.feed</c> le remplace par une autre adresse ou un dossier.
  /// </summary>
  public const string Feed = "https://github.com/LFR-54/immich-windows-edition/releases/latest/download";

  /// <summary>
  /// Clé publique de l'éditeur, qui signe chaque version avec <c>installer/publish.mjs</c>. Quiconque publie ses propres
  /// versions met ici la sienne.
  /// </summary>
  public const string PublisherKey =
    "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEVs46/r/X6NWMhqgaMSi1glEz3X4mtoLbYr1hSOjGivYEoO9FztJyNqj3AkRrMnpgqmh2gwt1wRAmNKvTFe5JaA==";
}

/// <summary>Installation que ce panneau pilote : son programme, ses données et son canal de commande.</summary>
public sealed record Place(string Root, string Data, string Instance)
{
  public string Program => Path.Combine(Root, Product.Program);

  /// <summary>Dossier du programme : celui qui contient le dossier du panneau.</summary>
  public static string Above => Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, ".."));

  /// <summary>Lit les options données par l'icône ; rend <c>null</c> si le panneau a été ouvert sans elles.</summary>
  public static Place? From(string[] args)
  {
    var options = args.Chunk(2).Where(pair => pair.Length == 2).ToLookup(pair => pair[0], pair => pair[1]);
    var (data, instance) = (options["--data"].FirstOrDefault(), options["--instance"].FirstOrDefault());
    return data is null || instance is null ? null : new Place(Above, data, instance);
  }

  public string Folder(string name) => Path.Combine(Data, name);

  /// <summary>Relance l'hôte, qui n'a pas à ouvrir un panneau : celui-ci est là.</summary>
  public void Launch() => Start(Program, "--background", "--data", Data);

  public static void Start(string program, params string[] args) =>
    Process.Start(new ProcessStartInfo(program, args) { UseShellExecute = false })?.Dispose();

  /// <summary>Exécute une commande de l'hôte et attend sa fin.</summary>
  /// <exception cref="RefusedException">Elle a échoué ; le message vient d'elle.</exception>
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

  /// <summary>Ouvre une adresse, un fichier ou un dossier avec le programme habituel de l'utilisateur.</summary>
  public static void Open(string target) => Process.Start(new ProcessStartInfo(target) { UseShellExecute = true })?.Dispose();
}
