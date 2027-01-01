using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;

namespace WindowsEdition.Panel.Controls;

/// <summary>Address where Immich is found. Without <paramref name="Url"/>, this way in is closed.</summary>
public sealed record Address(string Glyph, string Label, string? Url)
{
  /// <summary>The three ways in: this computer, the local network, the Internet.</summary>
  public static IEnumerable<Address> Of(Status status) =>
  [
    new("\uE977", Say("Cette machine", "This computer"), status.Url),
    .. status.Addresses.Cast<string?>().DefaultIfEmpty().Select(url => new Address("\uE701", Say("Réseau local", "Local network"), url)),
    new("\uE774", Say("À distance", "Remote"), status.PublicUrl.Length > 0 ? status.PublicUrl : null),
  ];
}

/// <summary>Addresses to open or to copy.</summary>
public sealed class Addresses : Group
{
  IReadOnlyList<Address> shown = [];

  /// <summary>Height to fill, for a list already placed in a frame: its rows then have none of their own.</summary>
  public double Room { get; set; }

  /// <summary>The user wants to open a way in that is closed.</summary>
  public event RoutedEventHandler? Wanted;

  public void Show(IEnumerable<Address> addresses)
  {
    // The status is read again every two seconds: remaking these rows would take the keyboard away from its button.
    if (addresses.SequenceEqual(shown)) return;
    shown = [.. addresses];
    Children.Clear();
    foreach (var address in shown) Children.Add(Room > 0 ? Short(address) : Line(address));
  }

  static Setting Line(Address address)
  {
    var open = new Button { Content = Say("Ouvrir", "Open"), Margin = new Thickness(8, 0, 0, 0) };
    open.Click += (_, _) => Place.Open(address.Url!);
    var buttons = new StackPanel { Orientation = Orientation.Horizontal, Children = { new CopyButton { Text = () => address.Url! }, open } };
    return new Setting { Glyph = address.Glyph, Header = address.Label, Note = address.Url, Content = buttons };
  }

  Grid Short(Address address)
  {
    var label = new TextBlock { Text = address.Label };
    label.SetResourceReference(StyleProperty, "Caption");
    var url = new TextBlock { Text = address.Url ?? Say("Désactivé", "Off"), TextTrimming = TextTrimming.CharacterEllipsis };
    if (address.Url is null) url.SetResourceReference(StyleProperty, "Quiet");
    var words = new StackPanel { VerticalAlignment = VerticalAlignment.Center, Children = { label, url } };
    var buttons = new StackPanel { Orientation = Orientation.Horizontal, VerticalAlignment = VerticalAlignment.Center };
    if (address.Url is { } target)
    {
      buttons.Children.Add(new CopyButton { Small = true, Text = () => target });
      buttons.Children.Add(Glyph("\uE8A7", Say("Ouvrir", "Open"), (_, _) => Place.Open(target)));
    }
    else
    {
      buttons.Children.Add(Glyph("\uE76C", Say("Configurer", "Set up"), (sender, e) => Wanted?.Invoke(sender, e)));
    }
    foreach (var button in buttons.Children.OfType<Button>()) AutomationProperties.SetHelpText(button, address.Label);
    Grid.SetColumn(buttons, 1);
    return new Grid
    {
      Height = Math.Max(48, Room / shown.Count),
      ColumnDefinitions = { new ColumnDefinition(), new ColumnDefinition { Width = GridLength.Auto } },
      Children = { words, buttons },
    };
  }

  static Button Glyph(string glyph, string name, RoutedEventHandler action)
  {
    var button = new Button { Content = glyph, ToolTip = name };
    button.SetResourceReference(StyleProperty, "GlyphButton");
    button.Click += action;
    return button;
  }
}
