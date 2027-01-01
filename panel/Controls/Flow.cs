using System.Windows;
using System.Windows.Controls;

namespace WindowsEdition.Panel.Controls;

/// <summary>
/// Content of a page, from top to bottom. It alone decides on the spacing: the same between all frames, a larger one
/// before a subtitle. What is hidden leaves no gap.
/// </summary>
public sealed class Flow : System.Windows.Controls.Panel
{
  public const double Gap = 12, BeforeHeading = 28;

  /// <summary>The element is a subtitle.</summary>
  public static readonly DependencyProperty HeadingProperty = DependencyProperty.RegisterAttached("Heading", typeof(bool), typeof(Flow));

  /// <summary>Space above the first visible element, if there is one.</summary>
  public double Above { get; set; }

  public static bool GetHeading(DependencyObject element) => (bool)element.GetValue(HeadingProperty);

  public static void SetHeading(DependencyObject element, bool value) => element.SetValue(HeadingProperty, value);

  protected override Size MeasureOverride(Size space)
  {
    var (width, height) = (0.0, 0.0);
    foreach (var (child, above) in Lines())
    {
      child.Measure(new Size(space.Width, double.PositiveInfinity));
      (width, height) = (Math.Max(width, child.DesiredSize.Width), height + above + child.DesiredSize.Height);
    }
    return new Size(width, height);
  }

  protected override Size ArrangeOverride(Size space)
  {
    var top = 0.0;
    foreach (var (child, above) in Lines())
    {
      top += above;
      child.Arrange(new Rect(0, top, space.Width, child.DesiredSize.Height));
      top += child.DesiredSize.Height;
    }
    return space;
  }

  IEnumerable<(UIElement Child, double Above)> Lines() =>
    InternalChildren.Cast<UIElement>().Where(child => child.Visibility != Visibility.Collapsed)
      .Select((child, index) => (child, index == 0 ? Above : GetHeading(child) ? BeforeHeading : Gap));
}

/// <summary>Left pane: everyday pages at the top, the others at the bottom.</summary>
public sealed class Rail : System.Windows.Controls.Panel
{
  protected override Size MeasureOverride(Size space)
  {
    var children = InternalChildren.Cast<UIElement>().ToList();
    foreach (var child in children) child.Measure(new Size(space.Width, double.PositiveInfinity));
    return new Size(children.Max(child => (double?)child.DesiredSize.Width) ?? 0, children.Sum(child => child.DesiredSize.Height));
  }

  protected override Size ArrangeOverride(Size space)
  {
    var sides = InternalChildren.Cast<UIElement>().ToLookup(child => DockPanel.GetDock(child) == Dock.Bottom);
    Stack(sides[false], 0);
    Stack(sides[true], Math.Max(space.Height - sides[true].Sum(child => child.DesiredSize.Height), sides[false].Sum(child => child.DesiredSize.Height)));
    return space;

    void Stack(IEnumerable<UIElement> children, double top)
    {
      foreach (var child in children)
      {
        child.Arrange(new Rect(0, top, space.Width, child.DesiredSize.Height));
        top += child.DesiredSize.Height;
      }
    }
  }
}