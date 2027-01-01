using System.Windows;

namespace WindowsEdition.Panel.Controls;

/// <summary>Colonnes égales, aussi nombreuses que la largeur le permet sans laisser de rangée incomplète.</summary>
public sealed class Tiles : System.Windows.Controls.Panel
{
  const double Gap = Flow.Gap;

  /// <summary>Largeur en dessous de laquelle une colonne ne descend pas.</summary>
  public double Least { get; set; } = 180;

  protected override Size MeasureOverride(Size space)
  {
    var children = Shown();
    var (columns, width) = Divide(space.Width, children.Count);
    foreach (var child in children) child.Measure(new Size(width, double.PositiveInfinity));
    var rows = Rows(children, columns).ToList();
    var height = rows.Sum() + Gap * Math.Max(rows.Count - 1, 0);
    return new Size(columns * (width + Gap) - Gap, height);
  }

  protected override Size ArrangeOverride(Size space)
  {
    var children = Shown();
    var (columns, width) = Divide(space.Width, children.Count);
    var top = 0.0;
    foreach (var (row, height) in Rows(children, columns).Index())
    {
      foreach (var (column, child) in children.Skip(row * columns).Take(columns).Index())
      {
        // Au point près, sinon l'arrondi de l'écran changerait l'espace entre deux colonnes.
        var (left, next) = (Math.Round(column * (width + Gap)), Math.Round((column + 1) * (width + Gap)));
        child.Arrange(new Rect(left, top, Math.Max(next - Gap - left, 0), height));
      }
      top += height + Gap;
    }
    return space;
  }

  List<UIElement> Shown() => [.. InternalChildren.Cast<UIElement>().Where(child => child.Visibility != Visibility.Collapsed)];

  (int Columns, double Width) Divide(double space, int count)
  {
    if (count == 0) return (1, 0);
    if (double.IsInfinity(space)) return (count, Least);
    var columns = Math.Clamp((int)((space + Gap) / (Least + Gap)), 1, count);
    while (count % columns != 0) columns--;
    return (columns, Math.Max((space + Gap) / columns - Gap, 0));
  }

  /// <summary>Hauteur de chaque rangée : celle de son élément le plus haut.</summary>
  static IEnumerable<double> Rows(List<UIElement> children, int columns) =>
    children.Chunk(columns).Select(row => row.Max(child => child.DesiredSize.Height));
}
