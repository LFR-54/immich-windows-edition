using System.Windows.Automation;
using System.Windows.Controls;

namespace WindowsEdition.Panel.Controls;

/// <summary>Graph in its frame: title, legend with the current values, curves.</summary>
public sealed partial class Graph : UserControl
{
  public Graph() => InitializeComponent();

  public string Title
  {
    get => Heading.Text;
    set
    {
      Heading.Text = value;
      AutomationProperties.SetName(Curves, $"{value}, {Say("dix dernières minutes", "last ten minutes")}");
    }
  }

  /// <summary>Shows the measurements, with how a value is written, the top of the scale and the threshold not to exceed.</summary>
  public void Show(IReadOnlyList<Reading> readings, Func<double, string> write, double maximum, (double Value, string Name) limit)
  {
    (Curves.Write, Curves.Maximum, Curves.Limit) = (write, maximum, limit.Value);
    (LimitName.Text, LimitValue.Text) = (limit.Name, write(limit.Value));
    Curves.Show(readings);
    if (readings.Count > 0) (Own.Text, Whole.Text) = (write(readings[^1].Own), write(readings[^1].Whole));
  }
}
