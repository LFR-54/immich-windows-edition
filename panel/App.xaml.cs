using System.Windows;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Markup;

namespace WindowsEdition.Panel;

/// <summary>Thème de Windows et styles communs à toutes les pages.</summary>
public sealed partial class App : Application
{
  public App()
  {
    InitializeComponent();
    // Le thème d'abord : il porte les textes de 12 à 14 points, et WPF retient la taille ordinaire dès qu'on touche à ses
    // éléments, comme ici. Dans l'autre ordre, tout texte en gras ou en gris resterait à 12.
    FrameworkElement.LanguageProperty.OverrideMetadata(
      typeof(FrameworkElement),
      new FrameworkPropertyMetadata(XmlLanguage.GetLanguage(Culture.IetfLanguageTag)));
    // La main sur tout ce qui se clique, y compris ce qu'on ajoutera ; les barres de défilement gardent la flèche.
    foreach (var type in (Type[])[typeof(ButtonBase), typeof(ListBoxItem), typeof(ComboBox), typeof(MenuItem)]) Point(type, Cursors.Hand);
    Point(typeof(RepeatButton), null);
    // Après le thème, sur lequel ces styles s'appuient.
    Resources.MergedDictionaries.Add(new ResourceDictionary { Source = new Uri("/ImmichWindowsEditionPanel;component/Styles.xaml", UriKind.Relative) });
  }

  static void Point(Type type, Cursor? cursor) => FrameworkElement.CursorProperty.OverrideMetadata(type, new FrameworkPropertyMetadata(cursor));
}