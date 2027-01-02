using System.Globalization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Media;

namespace WindowsEdition.Panel.Pages;

/// <summary>What each version brings: the latest in large, the earlier ones to unfold. Immich has its own notes.</summary>
public sealed partial class NotesPage : PageBase
{
  /// Earlier versions shown at first, and added at each request.
  const int Shelf = 5, More = 10;

  /// Earlier versions unfolded by the user.
  readonly HashSet<string> unfolded = [];

  Channel channel;

  /// Kind asked for; none: all of them.
  Sort? wanted;

  /// Earlier versions shown, at most.
  int shelf = Shelf;

  string? installed;

  public NotesPage()
  {
    InitializeComponent();
    Offer(Channels, "Segment", "Channel", Owner(Channel.Edition), true, () => Turn(Channel.Edition));
    Offer(Channels, "Segment", "Channel", Owner(Channel.Immich), false, () => Turn(Channel.Immich));
    Offer(Choices, "Chip", "Sort", Say("Tout", "All"), true, () => Keep(null));
    foreach (var sort in Enum.GetValues<Sort>()) Offer(Choices, "Chip", "Sort", Words(sort), false, () => Keep(sort));
  }

  /// <summary>The user is searching or filtering: everything that matches is shown unfolded.</summary>
  bool Filtering => wanted is not null || Query.Text.Trim().Length > 0;

  public override void Show(Status status)
  {
    if (installed == status.Version) return;
    installed = status.Version;
    Draw();
  }

  static string Owner(Channel channel) => channel == Channel.Edition ? Product.Name : "Immich";

  static void Offer(System.Windows.Controls.Panel place, string style, string group, string name, bool chosen, Action choose)
  {
    var choice = new RadioButton { Content = name, GroupName = group, IsChecked = chosen };
    if (place is WrapPanel) choice.Margin = new Thickness(0, 0, 8, 8);
    choice.SetResourceReference(StyleProperty, style);
    choice.Checked += (_, _) => choose();
    place.Children.Add(choice);
  }

  void Turn(Channel channel)
  {
    (this.channel, shelf) = (channel, Shelf);
    Draw();
  }

  void Keep(Sort? sort)
  {
    (wanted, shelf) = (sort, Shelf);
    Draw();
  }

  void Filter(object sender, TextChangedEventArgs e)
  {
    shelf = Shelf;
    Draw();
  }

  void ShowOlder(object sender, RoutedEventArgs e)
  {
    shelf += More;
    Draw();
  }

  void Draw()
  {
    var query = Query.Text.Trim();
    Hint.Visibility = If(Query.Text.Length == 0);
    Whose.Text = Owner(channel);
    var all = Releases.Of(channel);
    var kept = all.Select(notes => Choose(notes, query)).Where(shown => shown.Kinds.Length > 0).ToList();
    var latest = kept.Find(shown => shown.Version == all[0].Version);
    Latest.DataContext = LatestKinds.DataContext = latest;
    Latest.Visibility = LatestKinds.Visibility = If(latest is not null);
    LatestBadge.Visibility = If(latest?.Badge is not null);
    var past = kept.Where(shown => shown != latest).ToList();
    Past.ItemsSource = past.Take(shelf);
    Before.Visibility = Past.Visibility = If(past.Count > 0);
    OlderButton.Visibility = If(past.Count > shelf);
    OlderButton.Content = Say($"Versions plus anciennes ({past.Count - shelf})", $"Earlier versions ({past.Count - shelf})");
    Ending.Visibility = If(kept.Count > 0);
    Empty.Visibility = If(kept.Count == 0);
  }

  /// <summary>The notes asked for. A version searched by its number gives all of its own.</summary>
  Shown Choose(Notes notes, string query)
  {
    var named = notes.Version.Contains(query, StringComparison.OrdinalIgnoreCase);
    var kinds =
      from change in notes.Changes
      where (wanted is null || change.Sort == wanted) && (named || Holds(change.Text, query))
      group change by change.Sort into kind
      orderby kind.Key
      select new Kind(Words(kind.Key), Glyph(kind.Key), (Brush)FindResource(Hue(kind.Key)), [.. kind.OrderByDescending(change => change.Strong)]) { Whole = Filtering };
    var mine = installed is not null && notes.Version == (channel == Channel.Edition ? installed : Format.Immich(installed));
    return new Shown(notes, mine, Filtering || unfolded.Contains(notes.Version), [.. kinds]);
  }

  /// <summary>Regardless of accents and capitals.</summary>
  static bool Holds(string text, string query) =>
    Culture.CompareInfo.IndexOf(text, query, CompareOptions.IgnoreCase | CompareOptions.IgnoreNonSpace) >= 0;

  /// <summary>Remembers what the user unfolds. And not `Click`, which a screen reader does not send.</summary>
  void Unfold(object sender, RoutedEventArgs e)
  {
    if (Filtering || sender is not ToggleButton { DataContext: Shown shown } fold) return;
    if (fold.IsChecked == true) unfolded.Add(shown.Version);
    else unfolded.Remove(shown.Version);
  }

  void OpenVersion(object sender, RoutedEventArgs e) => Place.Open(Releases.Site(channel, ((Shown)Latest.DataContext).Version));

  void OpenSite(object sender, RoutedEventArgs e) => Place.Open(Releases.Site(channel));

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

/// <summary>Notes of the same kind, ready to be shown: the first ones, and the rest on request.</summary>
public sealed record Kind(string Name, string Glyph, Brush Hue, Change[] Changes)
{
  const int Limit = 5;

  /// One line alone is not worth a button.
  int Cut => Changes.Length > Limit + 1 ? Limit : Changes.Length;

  /// Follows the button: WPF makes the list again when Windows changes theme.
  public bool Whole { get; set; }

  public int Count => Changes.Length;
  public Change[] Few => Changes[..Cut];
  public Change[] Rest => Changes[Cut..];
  public string More => Say($"Afficher {Rest.Length} de plus", $"Show {Rest.Length} more");
  public string Less => Say("Réduire", "Show less");
  public string Summary => $"{Name}{Say(" : ", ": ")}{Count}";

  public override string ToString() => Summary;
}

/// <summary>Version as the page shows it.</summary>
public sealed record Shown(Notes Notes, bool Installed, bool Open, Kind[] Kinds)
{
  /// Follows the button: WPF makes the row again when Windows changes theme.
  public bool Open { get; set; } = Open;

  public string Version => Notes.Version;
  public string Title => $"Version {Version}";
  public string Date => Format.Calendar(Notes.Date);
  public string? Badge => Installed ? Say("Installée", "Installed") : null;

  public override string ToString() => Title;
}
