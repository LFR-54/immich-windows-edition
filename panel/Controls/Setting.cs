using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;

namespace WindowsEdition.Panel.Controls;

/// <summary>Ligne de réglage : une icône, un intitulé, une explication et, à droite, de quoi agir.</summary>
public sealed class Setting : HeaderedContentControl
{
  public static readonly DependencyProperty GlyphProperty = Property.Of<Setting, string>(nameof(Glyph));
  public static readonly DependencyProperty NoteProperty = Property.Of<Setting, string>(nameof(Note));
  public static readonly DependencyProperty BusyProperty = Property.Of<Setting, bool>(nameof(Busy));
  public static readonly DependencyProperty LeadsProperty = Property.Of<Setting, bool>(nameof(Leads));
  public static readonly DependencyProperty CornersProperty = Property.Of<Setting, CornerRadius>(nameof(Corners), new(18));

  public string? Glyph
  {
    get => (string?)GetValue(GlyphProperty);
    set => SetValue(GlyphProperty, value);
  }

  public string? Note
  {
    get => (string?)GetValue(NoteProperty);
    set => SetValue(NoteProperty, value);
  }

  /// <summary>Un travail est en cours : une barre court le long du cadre.</summary>
  public bool Busy
  {
    get => (bool)GetValue(BusyProperty);
    set => SetValue(BusyProperty, value);
  }

  /// <summary>La ligne mène ailleurs : toute sa surface se clique, comme le bouton qu'elle porte.</summary>
  public bool Leads
  {
    get => (bool)GetValue(LeadsProperty);
    set => SetValue(LeadsProperty, value);
  }

  /// <summary>Arrondis du cadre, que <see cref="Group"/> accorde à ceux de ses voisins.</summary>
  public CornerRadius Corners
  {
    get => (CornerRadius)GetValue(CornersProperty);
    set => SetValue(CornersProperty, value);
  }

  /// <summary>« Modifier… » ne dit pas quoi : un lecteur d'écran y ajoute l'intitulé de la ligne.</summary>
  public Setting() => Loaded += (_, _) =>
  {
    foreach (var button in Buttons(Content)) button.SetBinding(AutomationProperties.HelpTextProperty, Words(nameof(Header)));
  };

  static IEnumerable<Button> Buttons(object? content) => content switch
  {
    Button button => [button],
    System.Windows.Controls.Panel panel => panel.Children.OfType<object>().SelectMany(Buttons),
    _ => [],
  };

  protected override void OnMouseLeftButtonUp(MouseButtonEventArgs e)
  {
    base.OnMouseLeftButtonUp(e);
    if (Leads && !e.Handled && Content is Button button) button.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent, button));
  }

  /// <summary>Un lecteur d'écran annonce l'intitulé et l'explication avec l'interrupteur, le curseur ou la liste.</summary>
  protected override void OnContentChanged(object before, object after)
  {
    base.OnContentChanged(before, after);
    if (after is Button || after is not Control control) return;
    control.SetBinding(AutomationProperties.NameProperty, Words(nameof(Header)));
    control.SetBinding(AutomationProperties.HelpTextProperty, Words(nameof(Note)));
  }

  Binding Words(string property) => new(property) { Source = this, TargetNullValue = "" };
}

/// <summary>Chiffre à retenir, avec son nom et une précision.</summary>
public sealed class Tile : Control
{
  public static readonly DependencyProperty GlyphProperty = Property.Of<Tile, string>(nameof(Glyph));
  public static readonly DependencyProperty LabelProperty = Property.Of<Tile, string>(nameof(Label));
  public static readonly DependencyProperty ValueProperty = Property.Of<Tile, string>(nameof(Value));
  public static readonly DependencyProperty NoteProperty = Property.Of<Tile, string>(nameof(Note));
  public static readonly DependencyProperty HueProperty = Property.Of<Tile, Brush>(nameof(Hue));

  public string? Glyph
  {
    get => (string?)GetValue(GlyphProperty);
    set => SetValue(GlyphProperty, value);
  }

  public string? Label
  {
    get => (string?)GetValue(LabelProperty);
    set => SetValue(LabelProperty, value);
  }

  public string? Value
  {
    get => (string?)GetValue(ValueProperty);
    set => SetValue(ValueProperty, value);
  }

  public string? Note
  {
    get => (string?)GetValue(NoteProperty);
    set => SetValue(NoteProperty, value);
  }

  /// <summary>Couleur de l'icône et de son disque.</summary>
  public Brush? Hue
  {
    get => (Brush?)GetValue(HueProperty);
    set => SetValue(HueProperty, value);
  }

  protected override AutomationPeer OnCreateAutomationPeer() => new SpokenPeer(this, () => $"{Label} : {Value}. {Note}");
}
