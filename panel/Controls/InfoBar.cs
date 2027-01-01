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

/// <summary>Message in the page. Its content, on the right, lets the user answer it.</summary>
public sealed class InfoBar : ContentControl
{
  public static readonly DependencyProperty ToneProperty = Property.Of<InfoBar, Tone>(nameof(Tone));
  public static readonly DependencyProperty TitleProperty = Property.Of<InfoBar, string>(nameof(Title));
  public static readonly DependencyProperty TextProperty = Property.Of<InfoBar, string>(nameof(Text));
  public static readonly DependencyProperty ClosableProperty = Property.Of<InfoBar, bool>(nameof(Closable));

  /// <summary>The user closed the message.</summary>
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

  /// <summary>A screen reader announces the message when it appears.</summary>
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

  /// <summary>Shows this text, or hides the message if there is nothing to say.</summary>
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
