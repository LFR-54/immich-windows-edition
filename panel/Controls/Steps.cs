using System.Windows;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace WindowsEdition.Panel.Controls;

/// <summary>Steps of a start, of a stop or of a longer operation, from left to right.</summary>
public sealed class Steps : UniformGrid
{
  public Steps() => Rows = 1;

  public void Show(IReadOnlyList<Step> steps)
  {
    // Kept as long as the operation is the same: made again at each reading, the wheel would never turn.
    if (!Children.OfType<StepMark>().Select(mark => mark.Step).SequenceEqual(steps.Select(step => step.Name)))
    {
      Children.Clear();
      foreach (var (index, step) in steps.Index()) Children.Add(new StepMark(step.Name) { First = index == 0, Last = index == steps.Count - 1 });
    }
    foreach (var (mark, step) in Children.OfType<StepMark>().Zip(steps)) mark.Show(step);
  }
}

/// <summary>One step: a disc on the line that links it to its neighbors, its name and the time it took.</summary>
public sealed class StepMark(string step) : Control
{
  public static readonly DependencyProperty StateProperty = Property.Of<StepMark, StepState>(nameof(State));
  public static readonly DependencyProperty LabelProperty = Property.Of<StepMark, string>(nameof(Label));
  public static readonly DependencyProperty TimeProperty = Property.Of<StepMark, string>(nameof(Time));
  public static readonly DependencyProperty FirstProperty = Property.Of<StepMark, bool>(nameof(First));
  public static readonly DependencyProperty LastProperty = Property.Of<StepMark, bool>(nameof(Last));

  /// <summary>Name the host gives it, which does not depend on the language.</summary>
  public string Step => step;

  public StepState State
  {
    get => (StepState)GetValue(StateProperty);
    set => SetValue(StateProperty, value);
  }

  public string? Label
  {
    get => (string?)GetValue(LabelProperty);
    set => SetValue(LabelProperty, value);
  }

  public string? Time
  {
    get => (string?)GetValue(TimeProperty);
    set => SetValue(TimeProperty, value);
  }

  public bool First
  {
    get => (bool)GetValue(FirstProperty);
    set => SetValue(FirstProperty, value);
  }

  public bool Last
  {
    get => (bool)GetValue(LastProperty);
    set => SetValue(LastProperty, value);
  }

  public void Show(Step step)
  {
    (State, Label) = (step.State, step.Label);
    Time = step.State == StepState.Waiting ? "" : Format.Duration(step.Seconds);
  }

  string Word => State switch
  {
    StepState.Waiting => Say("en attente", "waiting"),
    StepState.Running => Say("en cours", "in progress"),
    StepState.Done => Say("terminé", "done"),
    _ => Say("échec", "failed"),
  };

  protected override AutomationPeer OnCreateAutomationPeer() => new SpokenPeer(this, () => $"{Label}{Say(" : ", ": ")}{Word} {Time}".TrimEnd());
}
