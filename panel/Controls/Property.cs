using System.Windows;
using System.Windows.Automation.Peers;

namespace WindowsEdition.Panel.Controls;

/// <summary>Déclare une propriété de contrôle en une ligne.</summary>
static class Property
{
  public static DependencyProperty Of<TOwner, TValue>(string name, TValue? initial = default, FrameworkPropertyMetadataOptions options = default) =>
    DependencyProperty.Register(name, typeof(TValue), typeof(TOwner), new FrameworkPropertyMetadata(initial, options));
}

/// <summary>Ce qu'un lecteur d'écran dit d'un élément dont le texte est dessiné par un modèle.</summary>
sealed class SpokenPeer(FrameworkElement owner, Func<string> words) : FrameworkElementAutomationPeer(owner)
{
  protected override string GetNameCore() => words();

  protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;

  protected override string GetClassNameCore() => Owner.GetType().Name;
}
