using System.Diagnostics;
using System.IO;
using System.Text;
using System.Windows;
using WindowsEdition.Panel;

namespace PanneauEssai;

/// <summary>
/// Essais du panneau, hors écran et sans voler le clavier. Usage :
/// <c>PanneauEssai captures</c> avec une photothèque inventée ;
/// <c>PanneauEssai captures clair</c> ou <c>sombre</c> dans un seul thème, pour lancer les deux ensemble ;
/// <c>PanneauEssai captures light</c> ou <c>dark</c> de même, en anglais ;
/// <c>PanneauEssai captures light dossier</c> avec ses données dans ce dossier neuf, celui que les images montrent ;
/// <c>PanneauEssai captures --instance canal --data dossier</c> sur une vraie, sans rien y changer.
/// </summary>
static class Program
{
  static int failures;

  public static void Check(string label, bool ok, object? detail = null)
  {
    if (!ok) failures++;
    Console.WriteLine($"{(ok ? "OK    " : "ÉCHEC ")} {label}{(detail is null ? "" : $" : {detail}")}");
  }

  [STAThread]
  static int Main(string[] args)
  {
    Console.OutputEncoding = Encoding.UTF8;
    // La langue d'abord, comme dans le vrai programme.
    Speech.Use(args is [_, "light" or "dark", ..] ? Tongue.En : Tongue.Fr);
    var app = new App { ShutdownMode = ShutdownMode.OnExplicitShutdown };
    using var bindings = new BindingFaults();
    app.DispatcherUnhandledException += (_, e) =>
    {
      Check("aucune erreur inattendue", false, e.Exception);
      e.Handled = true;
    };
    app.Startup += async (_, _) =>
    {
      try
      {
        var folder = Directory.CreateDirectory(args[0]).FullName;
        var theme = args is [_, "clair" or "sombre" or "light" or "dark", ..] ? args[1] : null;
        if (theme is null && Place.From(args[1..]) is { } place) await new Captures(folder, theme).Visit(place);
        else
        {
          await Logic.Run();
          await new Captures(folder, theme).Run(theme is null ? null : args.ElementAtOrDefault(2));
        }
        Check("toutes les liaisons de l'interface trouvent leur source", bindings.Texts.Count == 0, string.Join("\n  ", bindings.Texts.Distinct()));
        using var own = Process.GetCurrentProcess();
        Console.WriteLine($"mémoire privée du panneau, toutes pages visitées : {Format.Size(own.PrivateMemorySize64)}");
      }
      catch (Exception error)
      {
        Check("essai mené au bout", false, error);
      }
      Console.WriteLine(failures == 0 ? "TOUT EST BON" : $"{failures} ÉCHEC(S)");
      app.Shutdown(failures == 0 ? 0 : 1);
    };
    return app.Run();
  }

  /// <summary>WPF ne signale une liaison ratée que dans sa trace.</summary>
  sealed class BindingFaults : TraceListener
  {
    public BindingFaults()
    {
      PresentationTraceSources.Refresh();
      PresentationTraceSources.DataBindingSource.Listeners.Add(this);
      PresentationTraceSources.DataBindingSource.Switch.Level = SourceLevels.Warning;
    }

    public List<string> Texts { get; } = [];

    public override void Write(string? message) { }

    public override void WriteLine(string? message) => Texts.Add(message ?? "");
  }
}
