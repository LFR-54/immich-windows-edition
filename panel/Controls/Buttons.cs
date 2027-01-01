using System.Runtime.InteropServices;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;

namespace WindowsEdition.Panel.Controls;

/// <summary>Bouton qui copie un texte, et le dit un instant.</summary>
public sealed class CopyButton : Button
{
  bool small;

  public CopyButton() => Small = false;

  /// <summary>Réduit à une icône.</summary>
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

  /// <summary>Texte à copier, demandé au moment du clic.</summary>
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
      // Un autre programme tient le presse-papiers.
      Answer("\uE711", Say("Réessayez", "Try again"));
    }
    await Task.Delay(1500);
    Rest();
  }

  void Rest() => Answer("\uE8C8", Say("Copier", "Copy"));

  void Answer(string glyph, string word) => (Content, ToolTip) = small ? (glyph, word) : (word, null);
}

/// <summary>Bouton « … » : le clic ouvre le menu qu'on lui a donné.</summary>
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
