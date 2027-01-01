using System.Windows;
using System.Windows.Automation;
using System.Windows.Controls;
using System.Windows.Data;
using System.Windows.Input;
using System.Windows.Threading;

namespace WindowsEdition.Panel.Controls;

/// <summary>Texte à enregistrer. Ce qui vient de l'hôte n'écrase jamais une saisie en cours.</summary>
public sealed class Field : TextBox
{
  string saved = "";

  // Un contrôle dérivé ne reçoit pas de lui-même le style de celui dont il descend.
  public Field() => SetResourceReference(StyleProperty, typeof(TextBox));

  /// <summary>L'utilisateur a tapé autre chose que ce qui est enregistré.</summary>
  public bool Edited => Text.Trim() != saved;

  /// <summary>Montre ce qui est enregistré, sauf sous une saisie en cours.</summary>
  public void Keep(string text)
  {
    if (!Edited) Text = text;
    saved = text;
  }

  /// <summary>Rend la saisie, à enregistrer. Acceptée ou refusée, elle laisse ensuite la place à ce qui est enregistré.</summary>
  public string Take() => saved = Text.Trim();

  /// <summary>Oublie la saisie en cours.</summary>
  public void Reset() => Text = saved;
}

// Ces trois contrôles préviennent quand l'utilisateur change leur valeur, jamais quand le programme la leur donne.

/// <summary>Interrupteur.</summary>
public sealed class Switch : CheckBox
{
  public static readonly DependencyProperty WordProperty = Property.Of<Switch, string>(nameof(Word));

  bool quiet;

  public Switch() => Read();

  public event EventHandler? Changed;

  /// <summary>Son état, écrit à côté.</summary>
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

/// <summary>Liste de valeurs. Une valeur réglée ailleurs y prend sa place d'elle-même.</summary>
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

  /// <summary>Propose ces valeurs, de la plus petite à la plus grande.</summary>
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

  /// <summary>Fermée, la liste laisse la molette faire défiler la page au lieu de changer de valeur.</summary>
  protected override void OnMouseWheel(MouseWheelEventArgs e)
  {
    if (IsDropDownOpen) base.OnMouseWheel(e);
  }
}

/// <summary>Curseur en pour cent, suivi de sa valeur. Il prévient une fois posé, pas à chaque cran.</summary>
public sealed class Dial : UserControl
{
  readonly Slider slider = new() { Width = 180, IsSnapToTickEnabled = true, VerticalAlignment = VerticalAlignment.Center, Cursor = Cursors.Hand };
  readonly TextBlock text = new() { Width = 52, TextAlignment = TextAlignment.Right, VerticalAlignment = VerticalAlignment.Center };
  readonly DispatcherTimer settled = new() { Interval = TimeSpan.FromMilliseconds(400) };
  /// Vrai tant qu'aucune valeur n'a été donnée : poser les bornes déplace déjà le curseur.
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
      // L'utilisateur est en train de le déplacer : c'est lui qui a raison.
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
