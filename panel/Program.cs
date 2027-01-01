using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;

namespace WindowsEdition.Panel;

/// <summary>Point d'entrée. Un seul panneau par installation : en ouvrir un second ramène le premier devant.</summary>
static class Program
{
  const int AnyProcess = -1;

  [STAThread]
  static int Main(string[] args)
  {
    if (args is ["--latest", ..]) return Latest(args.ElementAtOrDefault(1) ?? "");
    if (Place.From(args) is not { } place)
    {
      LaunchHost();
      return 0;
    }
    using var call = new EventWaitHandle(false, EventResetMode.AutoReset, $@"Local\{place.Instance}-panneau", out var first);
    if (!first)
    {
      // Sans cette permission, Windows ferait seulement clignoter le panneau déjà ouvert.
      AllowSetForegroundWindow(AnyProcess);
      call.Set();
      return 0;
    }
    Use(Parse(Option(args, "--language")));
    var app = new App();
    var window = new MainWindow(place, new Session(new PipeHost(place.Instance)));
    app.DispatcherUnhandledException += (_, e) =>
    {
      window.Report(Say($"Erreur inattendue : {e.Exception.Message}", $"Unexpected error: {e.Exception.Message}"));
      e.Handled = true;
    };
    ThreadPool.RegisterWaitForSingleObject(call, (_, _) => window.Dispatcher.InvokeAsync(window.ComeForward), null, Timeout.Infinite, false);
    return app.Run(window);
  }

  /// <summary>
  /// Écrit la dernière version publiée, sans ouvrir de fenêtre : une fois par jour, l'hôte le demande pour prévenir
  /// l'utilisateur. Seule une description signée par l'éditeur compte.
  /// </summary>
  static int Latest(string chosen)
  {
    if (Feed.Choose(chosen) is not { Length: > 0 } address) return 0;
    try
    {
      Answer(Task.Run(() => new Feed(address, Product.PublisherKey).Read()).GetAwaiter().GetResult().Version);
      return 0;
    }
    catch (Exception error)
    {
      Answer(error.Message);
      return 1;
    }
  }

  /// <summary>L'hôte lit de l'UTF-8. <c>Console.Write</c> suivrait la page de codes de Windows.</summary>
  static void Answer(string text)
  {
    using var output = Console.OpenStandardOutput();
    output.Write(Encoding.UTF8.GetBytes(text));
  }

  static string? Option(string[] args, string name) => args.SkipWhile(arg => arg != name).Skip(1).FirstOrDefault();

  /// <summary>Panneau ouvert à la main : l'hôte, lui, sait où sont ses données et le rouvre avec ses options.</summary>
  static void LaunchHost()
  {
    try
    {
      Place.Start(Path.Combine(Place.Above, Product.Program));
    }
    catch (Win32Exception error)
    {
      MessageBox.Show(error.Message, Product.Name, MessageBoxButton.OK, MessageBoxImage.Error);
    }
  }

  [DllImport("user32.dll")]
  static extern bool AllowSetForegroundWindow(int process);
}
