using System.Globalization;

namespace WindowsEdition.Panel;

/// <summary>Nombres, tailles et dates tels qu'on les lit dans la langue choisie.</summary>
public static class Format
{
  const string TimeOfDay = @"hh\:mm";

  static string[] Units => Now.Tongue == Tongue.Fr ? ["octets", "Ko", "Mo", "Go", "To"] : ["bytes", "KB", "MB", "GB", "TB"];

  public static string Size(double bytes)
  {
    var units = Units;
    var unit = 0;
    for (; bytes >= 1000 && unit < units.Length - 1; unit++) bytes /= 1024;
    // Trois chiffres au plus : « 1,2 Go », « 12 Go », « 512 Mo ».
    return $"{bytes.ToString(unit > 0 && bytes < 9.95 ? "0.#" : "0", Culture)} {units[unit]}";
  }

  public static string Megabytes(double megabytes) => megabytes < 1 ? $"0 {Units[2]}" : Size(megabytes * 1024 * 1024);

  public static string Percent(double value) => $"{value.ToString(value is > 0 and < 9.95 ? "0.#" : "0", Culture)}{Say(" %", "%")}";

  /// <summary>Numéro d'une version, tel qu'il s'écrit : les cinq premières se sont enregistrées <c>4.0.1-5</c>.</summary>
  public static string Release(string version) => version.Replace('-', '.');

  /// <summary>Version d'Immich contenue dans une des nôtres : <c>4.0.1</c> pour <c>4.0.1.6</c>.</summary>
  public static string Immich(string version) => string.Join('.', version.Split('.', '-').Take(3));

  public static string Number(long count) => count.ToString("N0", Culture);

  /// <summary>Un nombre et ce qu'il compte. Zéro est au singulier en français, au pluriel en anglais.</summary>
  public static string Count(long count, string name) =>
    $"{Number(count)} {name}{(count == 1 || (count == 0 && Now.Tongue == Tongue.Fr) ? "" : "s")}";

  /// <summary>Date écrite par l'hôte, à l'heure de cette machine : <c>2026-01-05 03:30:00</c>.</summary>
  public static DateTime? Parse(string? date) =>
    DateTime.TryParseExact(date, "yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture, DateTimeStyles.None, out var parsed) ? parsed : null;

  public static DateTime Local(long milliseconds) => DateTimeOffset.FromUnixTimeMilliseconds(milliseconds).LocalDateTime;

  /// <summary>
  /// « aujourd'hui », « hier », « 12 mai », « 1er mai 2025 » ; « May 1, 2025 » en anglais. Bref : « 23 sept. », sans l'année.
  /// </summary>
  public static string Day(DateTime date, bool brief = false) => (DateTime.Today - date.Date).Days switch
  {
    0 => Say("aujourd'hui", "today"),
    1 => Say("hier", "yesterday"),
    _ when brief => Written(date, "MMM", "MMM d"),
    _ => Calendar(date, year: date.Year != DateTime.Today.Year),
  };

  /// <summary>Jour du calendrier, sans « hier » ni « aujourd'hui ».</summary>
  public static string Calendar(DateTime date, bool year = true) => year ? Written(date, "MMMM yyyy", "MMMM d, yyyy") : Written(date, "MMMM", "MMMM d");

  /// <summary>Mois et année seulement en français, où le premier du mois s'écrit « 1er ».</summary>
  static string Written(DateTime date, string french, string english) =>
    Say($"{(date.Day == 1 ? "1er" : date.Day)} {date.ToString(french, Culture)}", date.ToString(english, Culture));

  /// <summary>« aujourd'hui à 14:32 », « le 12 mai à 03:30 » ; « May 12 at 03:30 » en anglais.</summary>
  public static string Date(DateTime date)
  {
    var day = Day(date);
    return Say($"{(char.IsDigit(day[0]) ? "le " : "")}{day} à {date:HH:mm}", $"{day} at {date:HH:mm}");
  }

  /// <summary>Minutes depuis minuit d'une heure <c>HH:MM</c>.</summary>
  public static double Minutes(string time) => TimeSpan.ParseExact(time, TimeOfDay, CultureInfo.InvariantCulture).TotalMinutes;

  public static string Clock(double minutes) => TimeSpan.FromMinutes(minutes).ToString(TimeOfDay, CultureInfo.InvariantCulture);

  public static string Capital(string text) => text.Length == 0 ? text : $"{char.ToUpper(text[0], Culture)}{text[1..]}";

  /// <summary>Majuscule au début, point à la fin.</summary>
  public static string Sentence(string text) =>
    text.Length == 0 || text[^1] is '.' or '!' or '?' or '…' or ':' ? Capital(text) : $"{Capital(text)}.";
}