using System.Windows;
using System.Windows.Automation.Peers;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace WindowsEdition.Panel.Controls;

public enum Tone
{
  Info,
  Good,
  Warning,
  Bad,
}

/// <summary>Message dans la page. Son contenu, à droite, permet d'y répondre.</summary>
public sealed class InfoBar : ContentControl
{
  public static readonly DependencyProperty ToneProperty = Property.Of<InfoBar, Tone>(nameof(Tone));
  public static readonly DependencyProperty TitleProperty = Property.Of<InfoBar, string>(nameof(Title));
  public static readonly DependencyProperty TextProperty = Property.Of<InfoBar, string>(nameof(Text));
  public static readonly DependencyProperty ClosableProperty = Property.Of<InfoBar, bool>(nameof(Closable));

  /// <summary>L'utilisateur a fermé le message.</summary>
  public event EventHandler? Closed;

  public Tone Tone
  {
    get => (Tone)GetValue(ToneProperty);
    set => SetValue(ToneProperty, value);
  }

  public string? Title
  {
    get => (string?)GetValue(TitleProperty);
    set => SetValue(TitleProperty, value);
  }

  public string? Text
  {
    get => (string?)GetValue(TextProperty);
    set => SetValue(TextProperty, value);
  }

  public bool Closable
  {
    get => (bool)GetValue(ClosableProperty);
    set => SetValue(ClosableProperty, value);
  }

  /// <summary>Un lecteur d'écran annonce le message quand il apparaît.</summary>
  public bool Shown
  {
    get => Visibility == Visibility.Visible;
    set
    {
      if (value == Shown) return;
      Visibility = value ? Visibility.Visible : Visibility.Collapsed;
      if (value) UIElementAutomationPeer.FromElement(this)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
    }
  }

  /// <summary>Montre ce texte, ou cache le message s'il n'y a rien à dire.</summary>
  public void Say(string? text)
  {
    if (text is not null) Text = text;
    Shown = text is not null;
  }

  public override void OnApplyTemplate()
  {
    base.OnApplyTemplate();
    if (GetTemplateChild("Close") is not ButtonBase close) return;
    close.Click += (_, _) =>
    {
      Shown = false;
      Closed?.Invoke(this, EventArgs.Empty);
    };
  }

  protected override AutomationPeer OnCreateAutomationPeer() => new SpokenPeer(this, () => $"{Title} {Text}".Trim());
}
