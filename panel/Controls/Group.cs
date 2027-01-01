using System.Windows;
using System.Windows.Controls;

namespace WindowsEdition.Panel.Controls;

/// <summary>
/// Lignes de réglage qui vont ensemble : le groupe a de grands arrondis au-dehors, chaque ligne de petits à l'intérieur.
/// </summary>
public class Group : StackPanel
{
  const double Outer = 18, Inner = 6, Gap = 4;

  /// <summary>Refait à chaque mesure : une ligne qui se cache laisse sa place, et ses arrondis, à sa voisine.</summary>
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
