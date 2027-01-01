using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Media;

namespace WindowsEdition.Panel.Controls;

/// <summary>Setting row: an icon, a label, an explanation and, on the right, something to act with.</summary>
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

  /// <summary>Work is under way: a bar runs along the frame.</summary>
  public bool Busy
  {
    get => (bool)GetValue(BusyProperty);
    set => SetValue(BusyProperty, value);
  }

  /// <summary>The row leads elsewhere: its whole surface can be clicked, like the button it holds.</summary>
  public bool Leads
  {
    get => (bool)GetValue(LeadsProperty);
    set => SetValue(LeadsProperty, value);
  }

  /// <summary>Rounded corners of the frame, which <see cref="Group"/> matches with those of its neighbors.</summary>
  public CornerRadius Corners
  {
    get => (CornerRadius)GetValue(CornersProperty);
    set => SetValue(CornersProperty, value);
  }

  /// <summary>"Change…" does not say what: a screen reader adds the label of the row.</summary>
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

  /// <summary>A screen reader announces the label and the explanation with the switch, the slider or the list.</summary>
  protected override void OnContentChanged(object before, object after)
  {
    base.OnContentChanged(before, after);
    if (after is Button || after is not Control control) return;
    control.SetBinding(AutomationProperties.NameProperty, Words(nameof(Header)));
    control.SetBinding(AutomationProperties.HelpTextProperty, Words(nameof(Note)));
  }

  Binding Words(string property) => new(property) { Source = this, TargetNullValue = "" };
}

/// <summary>Figure to remember, with its name and a detail.</summary>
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

  /// <summary>Color of the icon and of its disc.</summary>
  public Brush? Hue
  {
    get => (Brush?)GetValue(HueProperty);
    set => SetValue(HueProperty, value);
  }

  protected override AutomationPeer OnCreateAutomationPeer() => new SpokenPeer(this, () => $"{Label} : {Value}. {Note}");
}
