using System.IO;
using System.Windows;
using System.Windows.Controls;

namespace WindowsEdition.Panel.Pages;

/// <summary>Last lines of the logs, to understand a failure or ask for help.</summary>
public sealed partial class LogsPage : PageBase
{
  const int Lines = 500;

  sealed record Journal(string Name, string Label);

  static Journal[] Journals =>
  [
    new("app", Product.Name),
    new("api", Say("Immich, interface", "Immich, interface")),
    new("microservices", Say("Immich, traitements", "Immich, background work")),
    new("ml", Say("Intelligence artificielle", "Artificial intelligence")),
    new("postgres", Say("Base de données", "Database")),
    new("valkey", Say("File des tâches", "Job queue")),
  ];

  bool reading;

  public LogsPage()
  {
    InitializeComponent();
    Copy.Text = () => Text.Text;
    Names.ItemsSource = Journals;
  }

  public override void Open()
  {
    if (Names.SelectedIndex < 0) Names.SelectedIndex = 0;
  }

  public override void Show(Status status) => Read();

  void Choose(object sender, SelectionChangedEventArgs e)
  {
    Text.Clear();
    Read();
  }

  async void Read()
  {
    if (reading || Names.SelectedItem is not Journal journal) return;
    reading = true;
    try
    {
      var lines = await Session.Ask<string[]>(new { cmd = "logs", name = journal.Name, lines = Lines });
      // The user may have chosen another one while it was being read.
      if (Names.SelectedItem.Equals(journal)) Put(lines.Length > 0 ? string.Join('\n', lines) : Say("Ce journal est vide.", "This log is empty."));
    }
    catch (IOException)
    {
      // The host has just closed: the window already says so.
    }
    finally
    {
      reading = false;
    }
  }

  /// <summary>Follows the end of the log, unless the user has scrolled up to read it or has selected something in it.</summary>
  void Put(string text)
  {
    if (text == Text.Text || Text.SelectionLength > 0) return;
    var follow = Text.VerticalOffset + Text.ViewportHeight >= Text.ExtentHeight - 1;
    var place = Text.VerticalOffset;
    Text.Text = text;
    if (follow) Text.ScrollToEnd();
    else Text.ScrollToVerticalOffset(place);
  }

  void OpenFolder(object sender, RoutedEventArgs e) => Place.Open(Shell.Place.Folder("logs"));
}
