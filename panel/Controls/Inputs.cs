using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Threading;

namespace WindowsEdition.Panel.Controls;

/// <summary>Text to save. What comes from the host never overwrites what is being typed.</summary>
public sealed class Field : TextBox
{
  string saved = "";

  // A derived control does not get by itself the style of the one it descends from.
  public Field() => SetResourceReference(StyleProperty, typeof(TextBox));

  /// <summary>The user typed something other than what is saved.</summary>
  public bool Edited => Text.Trim() != saved;

  /// <summary>Shows what is saved, except under something being typed.</summary>
  public void Keep(string text)
  {
    if (!Edited) Text = text;
    saved = text;
  }

  /// <summary>Returns what was typed, to be saved. Accepted or refused, it then gives way to what is saved.</summary>
  public string Take() => saved = Text.Trim();

  /// <summary>Forgets what is being typed.</summary>
  public void Reset() => Text = saved;
}

// These three controls tell when the user changes their value, never when the program gives it to them.

/// <summary>Interrupteur.</summary>
public sealed class Switch : CheckBox
{
  public static readonly DependencyProperty WordProperty = Property.Of<Switch, string>(nameof(Word));

  bool quiet;

  public Switch() => Read();

  public event EventHandler? Changed;

  /// <summary>Its state, written next to it.</summary>
  public string? Word
  {
    get => (string?)GetValue(WordProperty);
    private set => SetValue(WordProperty, value);
  }

  public bool On
  {
    get => IsChecked == true;
    set
    {
      quiet = true;
      IsChecked = value;
      quiet = false;
    }
  }

  protected override void OnChecked(RoutedEventArgs e)
  {
    base.OnChecked(e);
    Read();
    Announce();
  }

  protected override void OnUnchecked(RoutedEventArgs e)
  {
    base.OnUnchecked(e);
    Read();
    Announce();
  }

  void Read() => Word = On ? Say("Activé", "On") : Say("Désactivé", "Off");

  void Announce()
  {
    if (!quiet) Changed?.Invoke(this, EventArgs.Empty);
  }
}

/// <summary>List of values. A value set elsewhere takes its place in it by itself.</summary>
public sealed class Choice : ComboBox
{
  Func<double, string> name = value => value.ToString(Culture);
  bool quiet;

  public Choice()
  {
    SetResourceReference(StyleProperty, typeof(ComboBox));
    MinWidth = 120;
  }

  sealed record Item(double Value, string Name)
  {
    public override string ToString() => Name;
  }

  public event EventHandler? Changed;

  public double Value
  {
    get => SelectedItem is Item item ? item.Value : 0;
    set
    {
      quiet = true;
      var items = Items.Cast<Item>().ToList();
      var known = items.Find(item => item.Value == value);
      if (known is null)
      {
        known = new Item(value, name(value));
        Items.Insert(items.Count(item => item.Value < value), known);
      }
      SelectedItem = known;
      quiet = false;
    }
  }

  /// <summary>Offers these values, from the smallest to the largest.</summary>
  public void Offer(Func<double, string> name, params IEnumerable<double> values)
  {
    this.name = name;
    foreach (var value in values) Items.Add(new Item(value, name(value)));
  }

  protected override void OnSelectionChanged(SelectionChangedEventArgs e)
  {
    base.OnSelectionChanged(e);
    if (!quiet) Changed?.Invoke(this, EventArgs.Empty);
  }

  /// <summary>When closed, the list lets the mouse wheel scroll the page instead of changing its value.</summary>
  protected override void OnMouseWheel(MouseWheelEventArgs e)
  {
    if (IsDropDownOpen) base.OnMouseWheel(e);
  }
}

/// <summary>Slider in percent, followed by its value. It tells once released, not at each notch.</summary>
public sealed class Dial : UserControl
{
  readonly Slider slider = new() { Width = 180, IsSnapToTickEnabled = true, VerticalAlignment = VerticalAlignment.Center, Cursor = Cursors.Hand };
  readonly TextBlock text = new() { Width = 52, TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
  readonly DispatcherTimer settled = new() { Interval = TimeSpan.FromMilliseconds(400) };
  /// True until a value has been given: setting the bounds already moves the slider.
  bool quiet = true;

  public Dial()
  {
    IsTabStop = false;
    slider.SetBinding(AutomationProperties.NameProperty, Mirror(AutomationProperties.NameProperty));
    slider.SetBinding(AutomationProperties.HelpTextProperty, Mirror(AutomationProperties.HelpTextProperty));
    slider.ValueChanged += (_, _) => Moved();
    settled.Tick += (_, _) =>
    {
      settled.Stop();
      Changed?.Invoke(this, EventArgs.Empty);
    };
    Content = new StackPanel { Orientation = Orientation.Horizontal, Children = { slider, text } };
  }

  public event EventHandler? Changed;

  public double Minimum
  {
    get => slider.Minimum;
    set => slider.Minimum = value;
  }

  public double Maximum
  {
    get => slider.Maximum;
    set => slider.Maximum = value;
  }

  public double Step
  {
    get => slider.TickFrequency;
    set => slider.TickFrequency = slider.SmallChange = slider.LargeChange = value;
  }

  public double Value
  {
    get => slider.Value;
    set
    {
      // The user is moving it: the user is right.
      if (settled.IsEnabled) return;
      quiet = true;
      slider.Value = value;
      text.Text = Format.Percent(value);
      quiet = false;
    }
  }

  void Moved()
  {
    text.Text = Format.Percent(slider.Value);
    if (quiet) return;
    settled.Stop();
    settled.Start();
  }

  Binding Mirror(DependencyProperty property) => new() { Source = this, Path = new PropertyPath(property) };
}
