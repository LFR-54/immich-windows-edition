using System.Windows;
using System.Windows.Automation.Peers;

namespace WindowsEdition.Panel.Controls;

/// <summary>Declares a control property in one line.</summary>
static class Property
{
  public static DependencyProperty Of<TOwner, TValue>(string name, TValue? initial = default, FrameworkPropertyMetadataOptions options = default) =>
    DependencyProperty.Register(name, typeof(TValue), typeof(TOwner), new FrameworkPropertyMetadata(initial, options));
}

/// <summary>What a screen reader says of an element whose text is drawn by a template.</summary>
sealed class SpokenPeer(FrameworkElement owner, Func<string> words) : FrameworkElementAutomationPeer(owner)
{
  protected override string GetNameCore() => words();

  protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Text;

  protected override string GetClassNameCore() => Owner.GetType().Name;
}
