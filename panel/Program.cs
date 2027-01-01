using System.ComponentModel;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Windows;

namespace WindowsEdition.Panel;

/// <summary>Entry point. Only one panel per installation: opening a second one brings the first to the front.</summary>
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
      // Without this permission, Windows would only make the panel already open blink.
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
  /// Writes the last published version, without opening a window: once a day, the host asks for it to tell the
  /// user. Only a description signed by the publisher counts.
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

  /// <summary>The host reads UTF-8. <c>Console.Write</c> would follow the code page of Windows.</summary>
  static void Answer(string text)
  {
    using var output = Console.OpenStandardOutput();
    output.Write(Encoding.UTF8.GetBytes(text));
  }

  static string? Option(string[] args, string name) => args.SkipWhile(arg => arg != name).Skip(1).FirstOrDefault();

  /// <summary>Panel opened by hand: the host knows where its data is, and opens it again with its options.</summary>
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
