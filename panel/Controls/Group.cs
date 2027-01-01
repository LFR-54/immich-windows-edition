using System.Windows;
using System.Windows.Controls;

namespace WindowsEdition.Panel.Controls;

/// <summary>
/// Setting rows that belong together: the group has large rounded corners outside, each row small ones inside.
/// </summary>
public class Group : StackPanel
{
  const double Outer = 18, Inner = 6, Gap = 4;

  /// <summary>Done again at each measure: a row that hides leaves its place, and its corners, to its neighbor.</summary>
  protected override Size MeasureOverride(Size space)
  {
    var lines = Children.OfType<Setting>().Where(line => line.Visibility != Visibility.Collapsed).ToList();
    foreach (var (index, line) in lines.Index())
    {
      var (top, bottom) = (index == 0 ? Outer : Inner, index == lines.Count - 1 ? Outer : Inner);
      line.Corners = new CornerRadius(top, top, bottom, bottom);
      line.Margin = new Thickness(0, index == 0 ? 0 : Gap, 0, 0);
    }
    return base.MeasureOverride(space);
  }
}
