using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace WindowsEdition.Panel.Controls;

/// <summary>Button that copies a text, and says so for a moment.</summary>
public sealed class CopyButton : Button
{
  bool small;

  public CopyButton() => Small = false;

  /// <summary>Reduced to an icon.</summary>
  public bool Small
  {
    get => small;
    set
    {
      small = value;
      SetResourceReference(StyleProperty, value ? "GlyphButton" : typeof(Button));
      Rest();
    }
  }

  /// <summary>Text to copy, asked for at the moment of the click.</summary>
  public Func<string> Text { get; set; } = () => "";

  protected override async void OnClick()
  {
    base.OnClick();
    try
    {
      Clipboard.SetText(Text());
      Answer("\uE73E", Say("Copié", "Copied"));
    }
    catch (ExternalException)
    {
      // Another program is holding the clipboard.
      Answer("\uE711", Say("Réessayez", "Try again"));
    }
    await Task.Delay(1500);
    Rest();
  }

  void Rest() => Answer("\uE8C8", Say("Copier", "Copy"));

  void Answer(string glyph, string word) => (Content, ToolTip) = small ? (glyph, word) : (word, null);
}

/// <summary>"…" button: a click opens the menu it was given.</summary>
public sealed class MenuButton : Button
{
  public MenuButton()
  {
    SetResourceReference(StyleProperty, "GlyphButton");
    (Content, ToolTip) = ("\uE712", Say("Autres actions", "More actions"));
  }

  protected override void OnClick()
  {
    base.OnClick();
    if (ContextMenu is { } menu) (menu.PlacementTarget, menu.Placement, menu.IsOpen) = (this, PlacementMode.Bottom, true);
  }
}
