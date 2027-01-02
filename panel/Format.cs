using System.Globalization;

namespace WindowsEdition.Panel;

/// <summary>Numbers, sizes and dates as they are read in the chosen language.</summary>
public static class Format
{
  const string TimeOfDay = @"hh\:mm";

  static string[] Units => Now.Tongue == Tongue.Fr ? ["octets", "Ko", "Mo", "Go", "To"] : ["bytes", "KB", "MB", "GB", "TB"];

  public static string Size(double bytes)
  {
    var units = Units;
    var unit = 0;
    for (; bytes >= 1000 && unit < units.Length - 1; unit++) bytes /= 1024;
    // Three digits at most: "1.2 GB", "12 GB", "512 MB".
    return $"{bytes.ToString(unit > 0 && bytes < 9.95 ? "0.#" : "0", Culture)} {units[unit]}";
  }

  public static string Megabytes(double megabytes) => megabytes < 1 ? $"0 {Units[2]}" : Size(megabytes * 1024 * 1024);

  public static string Percent(double value) => $"{value.ToString(value is > 0 and < 9.95 ? "0.#" : "0", Culture)}{Say(" %", "%")}";

  /// <summary>Time an operation takes: "0.4 s", "12 s", "1 min 5 s".</summary>
  public static string Duration(double seconds) =>
    seconds < 9.95 ? $"{seconds.ToString("0.0", Culture)} s"
    : seconds < 59.5 ? $"{seconds.ToString("0", Culture)} s"
    : $"{(int)Math.Round(seconds) / 60} min {(int)Math.Round(seconds) % 60} s";

  /// <summary>Immich version contained in one of ours: <c>4.0.1</c> for <c>4.0.1.1</c>.</summary>
  public static string Immich(string version) => string.Join('.', version.Split('.', '-').Take(3));

  public static string Number(long count) => count.ToString("N0", Culture);

  /// <summary>A number and what it counts. Zero is singular in French, plural in English.</summary>
  public static string Count(long count, string name) =>
    $"{Number(count)} {name}{(count == 1 || (count == 0 && Now.Tongue == Tongue.Fr) ? "" : "s")}";

  /// <summary>Date written by the host, in the time of this computer: <c>2026-01-05 03:30:00</c>.</summary>
  public static DateTime? Parse(string? date) =>
    DateTime.TryParseExact(date, "yyyy-MM-dd HH:mm:ss", CultureInfo.InvariantCulture, DateTimeStyles.None, out var parsed) ? parsed : null;

  public static DateTime Local(long milliseconds) => DateTimeOffset.FromUnixTimeMilliseconds(milliseconds).LocalDateTime;

  /// <summary>
  /// "today", "yesterday", "May 12", "May 1, 2025"; "1er mai 2025" in French. In short: "Sep 23", without the year.
  /// </summary>
  public static string Day(DateTime date, bool brief = false) => (DateTime.Today - date.Date).Days switch
  {
    0 => Say("aujourd'hui", "today"),
    1 => Say("hier", "yesterday"),
    _ when brief => Written(date, "MMM", "MMM d"),
    _ => Calendar(date, year: date.Year != DateTime.Today.Year),
  };

  /// <summary>Calendar day, without "yesterday" or "today".</summary>
  public static string Calendar(DateTime date, bool year = true) => year ? Written(date, "MMMM yyyy", "MMMM d, yyyy") : Written(date, "MMMM", "MMMM d");

  /// <summary>Month and year only in French, where the first of the month is written "1er".</summary>
  static string Written(DateTime date, string french, string english) =>
    Say($"{(date.Day == 1 ? "1er" : date.Day)} {date.ToString(french, Culture)}", date.ToString(english, Culture));

  /// <summary>"today at 14:32", "May 12 at 03:30"; "le 12 mai à 03:30" in French.</summary>
  public static string Date(DateTime date)
  {
    var day = Day(date);
    return Say($"{(char.IsDigit(day[0]) ? "le " : "")}{day} à {date:HH:mm}", $"{day} at {date:HH:mm}");
  }

  /// <summary>Minutes since midnight of a time such as <c>HH:MM</c>.</summary>
  public static double Minutes(string time) => TimeSpan.ParseExact(time, TimeOfDay, CultureInfo.InvariantCulture).TotalMinutes;

  public static string Clock(double minutes) => TimeSpan.FromMinutes(minutes).ToString(TimeOfDay, CultureInfo.InvariantCulture);

  public static string Capital(string text) => text.Length == 0 ? text : $"{char.ToUpper(text[0], Culture)}{text[1..]}";

  /// <summary>Capital at the start, period at the end.</summary>
  public static string Sentence(string text) =>
    text.Length == 0 || text[^1] is '.' or '!' or '?' or '…' or ':' ? Capital(text) : $"{Capital(text)}.";
}