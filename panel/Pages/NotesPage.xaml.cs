using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace WindowsEdition.Panel.Pages;

/// <summary>Ce que chaque version apporte : la dernière en grand, les précédentes à déplier.</summary>
public sealed partial class NotesPage : PageBase
{
  /// Versions précédentes dépliées par l'utilisateur.
  readonly HashSet<string> unfolded = [];

  /// Sorte demandée ; aucune : toutes.
  Sort? wanted;

  string? installed;

  public NotesPage()
  {
    InitializeComponent();
    Offer(null, Say("Tout", "All"));
    foreach (var sort in Enum.GetValues<Sort>()) Offer(sort, Words(sort));
  }

  /// <summary>L'utilisateur cherche ou trie : tout ce qui répond se montre déplié.</summary>
  bool Filtering => wanted is not null || Query.Text.Trim().Length > 0;

  public override void Show(Status status)
  {
    if (installed == status.Version) return;
    installed = status.Version;
    Draw();
  }

  void Offer(Sort? sort, string name)
  {
    var choice = new RadioButton { Content = name, IsChecked = sort == wanted, Margin = new Thickness(0, 0, 8, 8) };
    choice.SetResourceReference(StyleProperty, "Chip");
    choice.Checked += (_, _) =>
    {
      wanted = sort;
      Draw();
    };
    Choices.Children.Add(choice);
  }

  void Filter(object sender, TextChangedEventArgs e) => Draw();

  void Draw()
  {
    var query = Query.Text.Trim();
    Hint.Visibility = If(Query.Text.Length == 0);
    var all = Releases.All;
    var kept = all.Select(notes => Keep(notes, query)).Where(shown => shown.Kinds.Length > 0).ToList();
    var latest = kept.Find(shown => shown.Version == all[0].Version);
    Latest.DataContext = LatestKinds.DataContext = latest;
    Latest.Visibility = LatestKinds.Visibility = If(latest is not null);
    LatestBadge.Visibility = If(latest?.Badge is not null);
    var past = kept.Where(shown => shown != latest).ToList();
    Past.ItemsSource = past;
    Before.Visibility = Past.Visibility = If(past.Count > 0);
    Empty.Visibility = If(kept.Count == 0);
  }

  /// <summary>Les notes demandées. Une version cherchée par son numéro donne toutes les siennes.</summary>
  Shown Keep(Notes notes, string query)
  {
    var named = notes.Version.Contains(query, StringComparison.OrdinalIgnoreCase);
    var kinds =
      from change in notes.Changes
      where (wanted is null || change.Sort == wanted) && (named || Holds(change.Text, query))
      group change by change.Sort into kind
      orderby kind.Key
      select new Kind(Words(kind.Key), Glyph(kind.Key), (Brush)FindResource(Hue(kind.Key)), [.. kind]);
    return new Shown(notes, notes.Version == installed, Filtering || unfolded.Contains(notes.Version), [.. kinds]);
  }

  /// <summary>Sans égard aux accents ni aux majuscules.</summary>
  static bool Holds(string text, string query) =>
    Culture.CompareInfo.IndexOf(text, query, CompareOptions.IgnoreCase | CompareOptions.IgnoreNonSpace) >= 0;

  /// <summary>Retient ce que l'utilisateur déplie. Et non `Click`, qu'un lecteur d'écran n'envoie pas.</summary>
  void Unfold(object sender, RoutedEventArgs e)
  {
    if (Filtering || sender is not ToggleButton { DataContext: Shown shown } fold) return;
    if (fold.IsChecked == true) unfolded.Add(shown.Version);
    else unfolded.Remove(shown.Version);
  }

  void OpenImmich(object sender, RoutedEventArgs e) =>
    Place.Open($"https://github.com/immich-app/immich/releases/tag/v{((Shown)Latest.DataContext).Immich}");

  static string Words(Sort sort) => sort switch
  {
    Sort.New => Say("Nouveautés", "New"),
    Sort.Better => Say("Améliorations", "Improvements"),
    Sort.Fixed => Say("Corrections", "Fixes"),
    _ => Say("Sécurité", "Security"),
  };

  static string Glyph(Sort sort) => sort switch
  {
    Sort.New => "\uE735",
    Sort.Better => "\uE74A",
    Sort.Fixed => "\uE90F",
    _ => "\uEA18",
  };

  static string Hue(Sort sort) => sort switch
  {
    Sort.New => "PetalBlue",
    Sort.Better => "PetalPink",
    Sort.Fixed => "PetalAmber",
    _ => "PetalGreen",
  };
}

/// <summary>Notes d'une même sorte, prêtes à s'afficher.</summary>
public sealed record Kind(string Name, string Glyph, Brush Hue, Change[] Changes)
{
  public string Summary => $"{Name}{Say(" : ", ": ")}{Changes.Length}";

  public override string ToString() => Summary;
}

/// <summary>Version telle que la page la montre.</summary>
public sealed record Shown(Notes Notes, bool Installed, bool Open, Kind[] Kinds)
{
  /// Suit le bouton : WPF refait la ligne quand Windows change de thème.
  public bool Open { get; set; } = Open;

  public string Version => Notes.Version;
  public string Title => $"Version {Version}";
  public string Date => Format.Calendar(Notes.Date);
  public string Immich => Notes.Immich;
  public string Link => Say($"Notes d'Immich {Immich}", $"Immich {Immich} notes");
  public string? Badge => Installed ? Say("Installée", "Installed") : null;

  public override string ToString() => Title;
}
