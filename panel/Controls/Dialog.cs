using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;

namespace WindowsEdition.Panel.Controls;

/// <summary>Question asked on top of the window.</summary>
public sealed class Dialog : ContentControl
{
  public static readonly DependencyProperty TitleProperty = Property.Of<Dialog, string>(nameof(Title));
  public static readonly DependencyProperty YesProperty = Property.Of<Dialog, string>(nameof(Yes));
  public static readonly DependencyProperty NoProperty = Property.Of<Dialog, string>(nameof(No));
  public static readonly DependencyProperty DangerProperty = Property.Of<Dialog, bool>(nameof(Danger));
  public static readonly DependencyProperty ReadyProperty = Property.Of<Dialog, bool>(nameof(Ready), true);
  public static readonly DependencyProperty BusyProperty = Property.Of<Dialog, bool>(nameof(Busy));
  public static readonly DependencyProperty StoppableProperty = Property.Of<Dialog, bool>(nameof(Stoppable));
  public static readonly DependencyProperty ProblemProperty = Property.Of<Dialog, string>(nameof(Problem));

  readonly TaskCompletionSource<bool> answer = new();

  readonly CancellationTokenSource stop = new();

  public Dialog()
  {
    No = Say("Annuler", "Cancel");
    Loaded += (_, _) => TakeFocus();
  }

  public string? Title
  {
    get => (string?)GetValue(TitleProperty);
    set => SetValue(TitleProperty, value);
  }

  /// <summary>Text of the main button, absent if there is nothing to accept.</summary>
  public string? Yes
  {
    get => (string?)GetValue(YesProperty);
    set => SetValue(YesProperty, value);
  }

  public string? No
  {
    get => (string?)GetValue(NoProperty);
    set => SetValue(NoProperty, value);
  }

  /// <summary>Accepting destroys something: the Enter key is not enough.</summary>
  public bool Danger
  {
    get => (bool)GetValue(DangerProperty);
    set => SetValue(DangerProperty, value);
  }

  /// <summary>Everything is filled in: the main button can be used.</summary>
  public bool Ready
  {
    get => (bool)GetValue(ReadyProperty);
    set => SetValue(ReadyProperty, value);
  }

  public bool Busy
  {
    get => (bool)GetValue(BusyProperty);
    set => SetValue(BusyProperty, value);
  }

  /// <summary>What the main button does can be interrupted: one can still give up, and <see cref="Stopped"/> says so.</summary>
  public bool Stoppable
  {
    get => (bool)GetValue(StoppableProperty);
    set => SetValue(StoppableProperty, value);
  }

  public string? Problem
  {
    get => (string?)GetValue(ProblemProperty);
    set => SetValue(ProblemProperty, value);
  }

  /// <summary>What the main button does before closing the question. An error is shown and leaves it open.</summary>
  public Func<Task> Accept { get; set; } = () => Task.CompletedTask;

  /// <summary>True if the user accepted and everything went well.</summary>
  public Task<bool> Answer => answer.Task;

  /// <summary>Cancelled when the question closes without being accepted.</summary>
  public CancellationToken Stopped => stop.Token;

  public void Close(bool accepted)
  {
    if (!accepted) stop.Cancel();
    answer.TrySetResult(accepted);
  }

  /// <summary>Presses the main button in place of the user.</summary>
  public async Task Act()
  {
    (Busy, Problem) = (true, null);
    try
    {
      await Accept();
      Close(true);
    }
    catch (Exception error)
    {
      Problem = Format.Sentence(error.Message);
    }
    Busy = false;
  }

  public override void OnApplyTemplate()
  {
    base.OnApplyTemplate();
    if (GetTemplateChild("YesButton") is ButtonBase yes) yes.Click += async (_, _) => await Act();
    if (GetTemplateChild("NoButton") is ButtonBase no) no.Click += (_, _) => Close(false);
  }

  void TakeFocus()
  {
    if (Danger && GetTemplateChild("NoButton") is UIElement no) no.Focus();
    else MoveFocus(new TraversalRequest(FocusNavigationDirection.First));
  }
}
