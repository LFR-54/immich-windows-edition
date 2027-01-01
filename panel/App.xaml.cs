using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Markup;

namespace WindowsEdition.Panel;

/// <summary>Windows theme and styles shared by every page.</summary>
public sealed partial class App : Application
{
  public App()
  {
    InitializeComponent();
    // The theme first: it carries the texts from 12 to 14 points, and WPF keeps the ordinary size as soon as its
    // elements are touched, as they are here. The other way round, any bold or gray text would stay at 12.
    FrameworkElement.LanguageProperty.OverrideMetadata(
      typeof(FrameworkElement),
      new FrameworkPropertyMetadata(XmlLanguage.GetLanguage(Culture.IetfLanguageTag)));
    // The hand on everything that can be clicked, including what will be added later; scroll bars keep the arrow.
    foreach (var type in (Type[])[typeof(ButtonBase), typeof(ListBoxItem), typeof(ComboBox), typeof(MenuItem)]) Point(type, Cursors.Hand);
    Point(typeof(RepeatButton), null);
    // After the theme, on which these styles rely.
    Resources.MergedDictionaries.Add(new ResourceDictionary { Source = new Uri("/ImmichWindowsEditionPanel;component/Styles.xaml", UriKind.Relative) });
  }

  static void Point(Type type, Cursor? cursor) => FrameworkElement.CursorProperty.OverrideMetadata(type, new FrameworkPropertyMetadata(cursor));
}