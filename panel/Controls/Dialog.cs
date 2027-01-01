using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;

namespace WindowsEdition.Panel.Controls;

/// <summary>Question posée par-dessus la fenêtre.</summary>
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

  /// <summary>Texte du bouton principal, absent s'il n'y a rien à accepter.</summary>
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

  /// <summary>Accepter détruit quelque chose : la touche Entrée n'y suffit pas.</summary>
  public bool Danger
  {
    get => (bool)GetValue(DangerProperty);
    set => SetValue(DangerProperty, value);
  }

  /// <summary>Tout est rempli : le bouton principal peut servir.</summary>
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

  /// <summary>Ce que fait le bouton principal s'interrompt : on peut encore renoncer, et <see cref="Stopped"/> le dit.</summary>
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

  /// <summary>Ce que fait le bouton principal avant de fermer la question. Une erreur s'affiche et la laisse ouverte.</summary>
  public Func<Task> Accept { get; set; } = () => Task.CompletedTask;

  /// <summary>Vrai si l'utilisateur a accepté et que tout s'est bien passé.</summary>
  public Task<bool> Answer => answer.Task;

  /// <summary>Annulé quand la question se ferme sans être acceptée.</summary>
  public CancellationToken Stopped => stop.Token;

  public void Close(bool accepted)
  {
    if (!accepted) stop.Cancel();
    answer.TrySetResult(accepted);
  }

  /// <summary>Appuie sur le bouton principal à la place de l'utilisateur.</summary>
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
