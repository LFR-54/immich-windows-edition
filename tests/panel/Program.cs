using System.Diagnostics;
using System.IO;
using System.Text;
using System.Windows;
using WindowsEdition.Panel;

namespace PanelTest;

/// <summary>
/// Tests of the panel, off screen and without stealing the keyboard. Usage:
/// <c>PanelTest captures</c> with an invented library;
/// <c>PanelTest captures clair</c> or <c>sombre</c> in a single theme, in French, to run both together;
/// <c>PanelTest captures light</c> or <c>dark</c> likewise, in English;
/// <c>PanelTest captures light folder</c> with its data in this new folder, the one the images show;
/// <c>PanelTest captures --instance pipe --data folder</c> on a real one, without changing anything in it.
/// </summary>
static class Program
{
  static int failures;

  public static void Check(string label, bool ok, object? detail = null)
  {
    if (!ok) failures++;
    Console.WriteLine($"{(ok ? "OK    " : "FAILED")} {label}{(detail is null ? "" : $": {detail}")}");
  }

  [STAThread]
  static int Main(string[] args)
  {
    Console.OutputEncoding = Encoding.UTF8;
    // The language first, as in the real program.
    Speech.Use(args is [_, "light" or "dark", ..] ? Tongue.En : Tongue.Fr);
    var app = new App { ShutdownMode = ShutdownMode.OnExplicitShutdown };
    using var bindings = new BindingFaults();
    app.DispatcherUnhandledException += (_, e) =>
    {
      Check("no unexpected error", false, e.Exception);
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
        Check("every binding of the interface finds its source", bindings.Texts.Count == 0, string.Join("\n  ", bindings.Texts.Distinct()));
        using var own = Process.GetCurrentProcess();
        Console.WriteLine($"private memory of the panel, all pages visited: {Format.Size(own.PrivateMemorySize64)}");
      }
      catch (Exception error)
      {
        Check("test completed", false, error);
      }
      Console.WriteLine(failures == 0 ? "ALL GOOD" : $"{failures} FAILED");
      app.Shutdown(failures == 0 ? 0 : 1);
    };
    return app.Run();
  }

  /// <summary>WPF only reports a failed binding in its trace.</summary>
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
