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

/// <summary>Ce que la fenêtre offre à ses pages.</summary>
public interface IShell
{
  Place Place { get; }
  Session Session { get; }

  /// <summary>Clé publique de qui signe les mises à jour.</summary>
  string Publisher { get; }

  /// <summary>Pose une question par-dessus la fenêtre ; rend vrai si l'utilisateur l'a menée au bout.</summary>
  Task<bool> Ask(Dialog dialog);

  /// <summary>Montre un problème en haut de la fenêtre ; <c>null</c> l'efface.</summary>
  void Report(string? problem);

  void Go(Section section);
}

/// <summary>Page du panneau. Elle ne garde rien : l'état et les réglages viennent toujours de l'hôte.</summary>
public class PageBase : UserControl
{
  public IShell Shell { get; init; } = null!;

  public string Title { get; set; } = "";

  /// <summary>La page occupe toute la hauteur et défile elle-même.</summary>
  public bool Fills { get; set; }

  protected Session Session => Shell.Session;

  /// <summary>La page vient à l'écran.</summary>
  public virtual void Open() => Fill(Session.Settings);

  /// <summary>La page ne servira plus : la langue change.</summary>
  public virtual void Leave() { }

  /// <summary>Montre l'état, relu toutes les deux secondes.</summary>
  public virtual void Show(Status status) { }

  /// <summary>Montre les réglages enregistrés.</summary>
  public virtual void Fill(Settings settings) { }

  protected static Visibility If(bool shown) => shown ? Visibility.Visible : Visibility.Collapsed;

  /// <summary>Va à la page que porte le bouton.</summary>
  protected void Visit(object sender, RoutedEventArgs e) => Shell.Go((Section)((FrameworkElement)sender).Tag);

  // ----- Questions -----

  /// <summary>Paragraphe d'une question, avec un espace dessous si quelque chose le suit.</summary>
  protected static TextBlock Words(string text, double below = 0) =>
    new() { Text = text, TextWrapping = TextWrapping.Wrap, Margin = new Thickness(0, 0, 0, below) };

  /// <summary>Annonce un résultat : il n'y a qu'à refermer.</summary>
  protected Task Tell(string title, string text) => Shell.Ask(new Dialog { Title = title, No = Say("Fermer", "Close"), Content = Words(text) });

  /// <summary>Demande confirmation, puis agit. Un échec s'affiche dans la question elle-même.</summary>
  protected Task<bool> Confirm(string title, string text, string yes, Func<Task> action, bool danger = false) =>
    Shell.Ask(new Dialog { Title = title, Yes = yes, Danger = danger, Content = Words(text), Accept = action });

  /// <summary>
  /// Demande un secret, une seconde fois s'il est nouveau, puis s'en sert. <paramref name="name"/> le désigne,
  /// <paramref name="text"/> précède les champs et <paramref name="more"/> les suit.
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
        // Rien à redire tant que la seconde fois est en cours de frappe.
        dialog.Problem = !same && second.Password.Length >= first.Password.Length ? Say("Les deux saisies diffèrent.", "The two entries differ.") : null;
      };
    }
    (dialog.Content, dialog.Ready) = (fields, false);
    dialog.Accept = () => use(first.Password);
    return Shell.Ask(dialog);
  }

  // ----- Actions -----

  /// <summary>Exécute ce que l'utilisateur demande. Le bouton attend la fin ; un refus s'affiche en haut de la fenêtre.</summary>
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

  /// <summary>Enregistre un réglage. S'il est refusé, la page remontre le vrai.</summary>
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
