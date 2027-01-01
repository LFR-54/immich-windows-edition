global using static WindowsEdition.Panel.Speech;

using System.ComponentModel;
using System.Globalization;
using System.Windows;
using System.Windows.Data;
using System.Windows.Markup;

namespace WindowsEdition.Panel;

public enum Tongue
{
  Fr,
  En,
}

/// <summary>
/// Langue de l'interface. Chaque texte s'écrit dans les deux langues, à l'endroit même où il sert : <c>Say</c> dans le
/// code, <c>{local:Say}</c> dans les pages.
/// </summary>
public sealed class Speech : INotifyPropertyChanged
{
  static readonly CultureInfo French = CultureInfo.GetCultureInfo("fr-FR"), English = CultureInfo.GetCultureInfo("en-US");

  Speech() { }

  public event PropertyChangedEventHandler? PropertyChanged;

  public static Speech Now { get; } = new();

  /// <summary>Écriture des nombres et des dates.</summary>
  public static CultureInfo Culture { get; private set; } = French;

  public Tongue Tongue { get; private set; }

  public static string Say(string french, string english) => Now.Tongue == Tongue.Fr ? french : english;

  /// <summary>Change de langue. Les textes des pages déjà ouvertes suivent ; ceux que le code a posés sont à refaire.</summary>
  public static void Use(Tongue tongue)
  {
    Culture = tongue == Tongue.Fr ? French : English;
    CultureInfo.CurrentCulture = CultureInfo.CurrentUICulture = Culture;
    Now.Tongue = tongue;
    Now.PropertyChanged?.Invoke(Now, new PropertyChangedEventArgs(nameof(Tongue)));
  }

  /// <summary>Langue donnée par l'icône ; celle de Windows si le panneau s'ouvre sans elle.</summary>
  public static Tongue Parse(string? name) =>
    Enum.TryParse<Tongue>(name, ignoreCase: true, out var tongue) ? tongue
    : CultureInfo.InstalledUICulture.TwoLetterISOLanguageName == "fr" ? Tongue.Fr
    : Tongue.En;
}

/// <summary>Texte d'une page dans les deux langues : <c>{local:Say 'Ouvrir', 'Open'}</c>.</summary>
public sealed class SayExtension(string french, string english) : MarkupExtension, IValueConverter
{
  public override object ProvideValue(IServiceProvider services)
  {
    // Une propriété ordinaire ne sait pas suivre un changement : elle reçoit le texte du moment.
    var target = (IProvideValueTarget?)services.GetService(typeof(IProvideValueTarget));
    if (target?.TargetProperty is not DependencyProperty) return Speech.Say(french, english);
    var binding = new Binding(nameof(Speech.Tongue)) { Source = Now, Mode = BindingMode.OneWay, Converter = this };
    return binding.ProvideValue(services);
  }

  public object Convert(object value, Type type, object parameter, CultureInfo culture) => Speech.Say(french, english);

  public object ConvertBack(object value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}