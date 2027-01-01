using System.IO;
using System.Windows;
using WindowsEdition.Panel.Controls;

namespace WindowsEdition.Panel.Pages;

/// <summary>Ce que le serveur consomme, et les limites qu'on lui donne.</summary>
public sealed partial class ResourcesPage : PageBase
{
  /// Durée montrée par les graphiques, en millisecondes.
  const long Span = 600_000;

  const double Evening = 22 * 60, Morning = 7 * 60;

  readonly List<Sample> samples = [];
  bool reading;

  public ResourcesPage()
  {
    InitializeComponent();
    double[] sizes = [1024, 1536, 2048, 3072, 4096, 6144, 8192];
    Free.Offer(Format.Megabytes, sizes);
    Most.Offer(Format.Megabytes, sizes);
    var halves = Enumerable.Range(0, 48).Select(index => index * 30.0).ToList();
    From.Offer(Format.Clock, halves);
    To.Offer(Format.Clock, halves);
    Idle.Offer(minutes => Format.Count((long)minutes, "minute"), 1, 5, 15, 30, 60);
  }

  public override void Show(Status status)
  {
    var working = status.PauseText is null;
    PauseRow.Note = !status.IsUp ? status.Mood.Word : working ? Say("Actifs", "Active") : Say($"En pause : {status.PauseText}", $"Paused: {status.PauseText}");
    ResumeButton.Visibility = If(status.Paused == Panel.Pause.User);
    HourButton.Visibility = PauseButton.Visibility = If(status.Paused != Panel.Pause.User);
    PauseRow.IsEnabled = status.IsUp;
    Draw(status.Machine.TotalMb);
  }

  /// <summary>Ajoute aux courbes les mesures prises depuis la dernière fois.</summary>
  async void Draw(double total)
  {
    if (reading) return;
    reading = true;
    try
    {
      var after = samples.Count > 0 ? samples[^1].Time : 0;
      samples.AddRange(await Session.Ask<Sample[]>(new { cmd = "history", after }));
    }
    catch (IOException)
    {
      // L'hôte vient de se fermer : la fenêtre le dit déjà.
    }
    finally
    {
      reading = false;
    }
    if (samples.Count == 0) return;
    var oldest = samples[^1].Time - Span;
    samples.RemoveAll(sample => sample.Time < oldest);

    var limits = Session.Settings.Limits;
    Processor.Show(
      samples.ConvertAll(sample => new Reading(Format.Local(sample.Time), sample.OwnCpu, sample.Cpu)),
      Format.Percent, 100, (limits.CpuPercent, Say("Plafond des traitements", "Background limit")));
    Memory.Show(
      samples.ConvertAll(sample => new Reading(Format.Local(sample.Time), sample.OwnMb, total - sample.FreeMb)),
      Format.Megabytes, total, (total - limits.MinFreeMb, Say("Pause des traitements", "Background pause")));
  }

  public override void Fill(Settings settings)
  {
    var limits = settings.Limits;
    Cap.Value = limits.CpuPercent;
    Playback.Value = limits.PlaybackPercent;
    Free.Value = limits.MinFreeMb;
    Most.Value = limits.MaxHeavyMb;
    Window.On = limits.Window is not null;
    (From.Value, To.Value) = limits.Window is [var from, var to] ? (Format.Minutes(from), Format.Minutes(to)) : (Evening, Morning);
    Hours.Visibility = If(Window.On);
    Recognition.On = settings.Ml.Enabled;
    Idle.Value = settings.Ml.IdleMinutes;
    IdleRow.Visibility = If(Recognition.On);
  }

  void PauseAnHour(object sender, RoutedEventArgs e) => Do(() => Session.Order(new { cmd = "pause", minutes = 60 }), sender);

  void Pause(object sender, RoutedEventArgs e) => Do(() => Session.Order("pause"), sender);

  void Resume(object sender, RoutedEventArgs e) => Do(() => Session.Order("resume"), sender);

  void ChangeCap(object? sender, EventArgs e) => Save(new { limits = new { cpuPercent = Cap.Value } });

  void ChangePlayback(object? sender, EventArgs e) => Save(new { limits = new { playbackPercent = Playback.Value } });

  void ChangeFree(object? sender, EventArgs e) => Save(new { limits = new { minFreeMb = Free.Value } });

  void ChangeMost(object? sender, EventArgs e) => Save(new { limits = new { maxHeavyMb = Most.Value } });

  void ChangeWindow(object? sender, EventArgs e)
  {
    string[]? window = Window.On ? [Format.Clock(From.Value), Format.Clock(To.Value)] : null;
    Save(new { limits = new { window } });
  }

  void ChangeRecognition(object? sender, EventArgs e) => Save(new { ml = new { enabled = Recognition.On } });

  void ChangeIdle(object? sender, EventArgs e) => Save(new { ml = new { idleMinutes = Idle.Value } });
}
