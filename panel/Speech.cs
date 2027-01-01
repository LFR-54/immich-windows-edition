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
/// Language of the interface. Each text is written in both languages, right where it is used: <c>Say</c> in the
/// code, <c>{local:Say}</c> in the pages.
/// </summary>
public sealed class Speech : INotifyPropertyChanged
{
  static readonly CultureInfo French = CultureInfo.GetCultureInfo("fr-FR"), English = CultureInfo.GetCultureInfo("en-US");

  Speech() { }

  public event PropertyChangedEventHandler? PropertyChanged;

  public static Speech Now { get; } = new();

  /// <summary>How numbers and dates are written.</summary>
  public static CultureInfo Culture { get; private set; } = French;

  public Tongue Tongue { get; private set; }

  public static string Say(string french, string english) => Now.Tongue == Tongue.Fr ? french : english;

  /// <summary>Changes language. The texts of pages already open follow; those set by the code have to be set again.</summary>
  public static void Use(Tongue tongue)
  {
    Culture = tongue == Tongue.Fr ? French : English;
    CultureInfo.CurrentCulture = CultureInfo.CurrentUICulture = Culture;
    Now.Tongue = tongue;
    Now.PropertyChanged?.Invoke(Now, new PropertyChangedEventArgs(nameof(Tongue)));
  }

  /// <summary>Language given by the icon; that of Windows if the panel opens without it.</summary>
  public static Tongue Parse(string? name) =>
    Enum.TryParse<Tongue>(name, ignoreCase: true, out var tongue) ? tongue
    : CultureInfo.InstalledUICulture.TwoLetterISOLanguageName == "fr" ? Tongue.Fr
    : Tongue.En;
}

/// <summary>Text of a page in both languages: <c>{local:Say 'Ouvrir', 'Open'}</c>.</summary>
public sealed class SayExtension(string french, string english) : MarkupExtension, IValueConverter
{
  public override object ProvideValue(IServiceProvider services)
  {
    // An ordinary property cannot follow a change: it gets the text of the moment.
    var target = (IProvideValueTarget?)services.GetService(typeof(IProvideValueTarget));
    if (target?.TargetProperty is not DependencyProperty) return Speech.Say(french, english);
    var binding = new Binding(nameof(Speech.Tongue)) { Source = Now, Mode = BindingMode.OneWay, Converter = this };
    return binding.ProvideValue(services);
  }

  public object Convert(object value, Type type, object parameter, CultureInfo culture) => Speech.Say(french, english);

  public object ConvertBack(object value, Type type, object parameter, CultureInfo culture) => throw new NotSupportedException();
}