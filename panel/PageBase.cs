using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using WindowsEdition.Panel.Controls;

namespace WindowsEdition.Panel;

public enum Section
{
  Home,
  Resources,
  Sharing,
  Backups,
  Updates,
  Logs,
  Notes,
  Options,
}

/// <summary>What the window offers its pages.</summary>
public interface IShell
{
  Place Place { get; }
  Session Session { get; }

  /// <summary>Public key of whoever signs the updates.</summary>
  string Publisher { get; }

  /// <summary>Asks a question on top of the window; returns true if the user saw it through.</summary>
  Task<bool> Ask(Dialog dialog);

  /// <summary>Shows a problem at the top of the window; <c>null</c> clears it.</summary>
  void Report(string? problem);

  void Go(Section section);
}

/// <summary>Page of the panel. It keeps nothing: the status and the settings always come from the host.</summary>
public class PageBase : UserControl
{
  public IShell Shell { get; init; } = null!;

  public string Title { get; set; } = "";

  /// <summary>The page takes the whole height and scrolls by itself.</summary>
  public bool Fills { get; set; }

  protected Session Session => Shell.Session;

  /// <summary>The page comes on screen.</summary>
  public virtual void Open() => Fill(Session.Settings);

  /// <summary>The page will not be used any more: the language is changing.</summary>
  public virtual void Leave() { }

  /// <summary>Shows the status, read again every two seconds.</summary>
  public virtual void Show(Status status) { }

  /// <summary>Shows the saved settings.</summary>
  public virtual void Fill(Settings settings) { }

  protected static Visibility If(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;

  /// <summary>Goes to the page held by the button.</summary>
  protected void Visit(object sender, RoutedEventArgs e) => Shell.Go((Section)((FrameworkElement)sender).Tag);

  // ----- Questions -----

  /// <summary>Paragraph of a question, with a space below if something follows it.</summary>
  protected static TextBlock Words(string text, double below = 0) =>
    new() { Text = text, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, below) };

  /// <summary>Announces a result: all there is to do is close it.</summary>
  protected Task Tell(string title, string text) => Shell.Ask(new Dialog { Title = title, No = Say("Fermer", "Close"), Content = Words(text) });

  /// <summary>Asks for confirmation, then acts. A failure is shown in the question itself.</summary>
  protected Task<bool> Confirm(string title, string text, string yes, Func<Task> action, bool danger = false) =>
    Shell.Ask(new Dialog { Title = title, Yes = yes, Danger = danger, Content = Words(text), Accept = action });

  /// <summary>
  /// Asks for a secret, a second time if it is new, then uses it. <paramref name="name"/> names it,
  /// <paramref name="text"/> comes before the fields and <paramref name="more"/> after them.
  /// </summary>
  protected Task<bool> AskSecret(Dialog dialog, string? text, string name, int shortest, bool twice, Func<string, Task> use, params UIElement[] more)
  {
    var (first, second) = (new PasswordBox(), new PasswordBox());
    var fields = new StackPanel();
    void Add(PasswordBox box, string label, double above)
    {
      fields.Children.Add(new Label { Content = label, Target = box, Padding = new Thickness(0, above, 0, 4) });
      fields.Children.Add(box);
    }

    if (text is not null) fields.Children.Add(Words(text, below: 12));
    Add(first, Say($"{name}, {shortest} caractères au moins", $"{name}, at least {shortest} characters"), above: 0);
    if (twice) Add(second, Say("Une seconde fois", "Once more"), above: 12);
    foreach (var each in more) fields.Children.Add(each);
    foreach (var box in (PasswordBox[])[first, second])
    {
      box.PasswordChanged += (_, _) =>
      {
        var same = !twice || first.Password == second.Password;
        dialog.Ready = same && first.Password.Length >= shortest;
        // Nothing to say while the second one is being typed.
        dialog.Problem = !same && second.Password.Length >= first.Password.Length ? Say("Les deux saisies diffèrent.", "The two entries differ.") : null;
      };
    }
    (dialog.Content, dialog.Ready) = (fields, false);
    dialog.Accept = () => use(first.Password);
    return Shell.Ask(dialog);
  }

  // ----- Actions -----

  /// <summary>Does what the user asks. The button waits for the end; a refusal is shown at the top of the window.</summary>
  protected async void Do(Func<Task> action, object? source = null)
  {
    var button = source as ButtonBase;
    var focused = button?.IsKeyboardFocused == true;
    button?.IsEnabled = false;
    Shell.Report(null);
    try
    {
      await action();
    }
    catch (Exception error)
    {
      Shell.Report(Format.Sentence(error.Message));
    }
    button?.IsEnabled = true;
    if (focused) button?.Focus();
  }

  /// <summary>Saves a setting. If it is refused, the page shows the real one again.</summary>
  protected void Save(object settings) => Do(async () =>
  {
    try
    {
      await Session.Save(settings);
    }
    finally
    {
      Fill(Session.Settings);
    }
  });
}
