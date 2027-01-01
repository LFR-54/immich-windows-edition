using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Documents;
using System.Windows.Input;
using System.Windows.Media;

namespace WindowsEdition.Panel.Controls;

/// <summary>Mesure à un instant : la part d'Immich, et toute la machine.</summary>
public readonly record struct Reading(DateTime Time, double Own, double Whole);

/// <summary>
/// Dix dernières minutes d'une mesure : Immich en couleur, toute la machine en gris, un seuil en pointillés.
/// La souris ou les flèches du clavier donnent les valeurs d'un instant.
/// </summary>
public sealed class Chart : FrameworkElement
{
  const FrameworkPropertyMetadataOptions Drawn = FrameworkPropertyMetadataOptions.AffectsRender;

  /// Place des graduations à gauche, des heures en bas, et de la moitié d'un texte en haut.
  const double Left = 52, Bottom = 22, Top = 8;

  static readonly TimeSpan Span = TimeSpan.FromMinutes(10);

  /// Au-delà, des mesures manquent : la courbe s'interrompt au lieu d'inventer.
  static readonly TimeSpan Hole = TimeSpan.FromSeconds(12);

  public static readonly DependencyProperty AccentProperty = Property.Of<Chart, Brush>(nameof(Accent), Brushes.RoyalBlue, Drawn);
  public static readonly DependencyProperty MutedProperty = Property.Of<Chart, Brush>(nameof(Muted), Brushes.Gray, Drawn);
  public static readonly DependencyProperty GridProperty = Property.Of<Chart, Brush>(nameof(Grid), Brushes.LightGray, Drawn);
  public static readonly DependencyProperty InkProperty = Property.Of<Chart, Brush>(nameof(Ink), Brushes.Black, Drawn);
  public static readonly DependencyProperty QuietInkProperty = Property.Of<Chart, Brush>(nameof(QuietInk), Brushes.DimGray, Drawn);
  public static readonly DependencyProperty BubbleProperty = Property.Of<Chart, Brush>(nameof(Bubble), Brushes.White, Drawn);
  public static readonly DependencyProperty BubbleEdgeProperty = Property.Of<Chart, Brush>(nameof(BubbleEdge), Brushes.LightGray, Drawn);

  IReadOnlyList<Reading> readings = [];

  /// Instant montré. Un rang ne conviendrait pas : la courbe avance toute seule.
  DateTime? picked;

  public Brush Accent
  {
    get => (Brush)GetValue(AccentProperty);
    set => SetValue(AccentProperty, value);
  }

  public Brush Muted
  {
    get => (Brush)GetValue(MutedProperty);
    set => SetValue(MutedProperty, value);
  }

  public Brush Grid
  {
    get => (Brush)GetValue(GridProperty);
    set => SetValue(GridProperty, value);
  }

  public Brush Ink
  {
    get => (Brush)GetValue(InkProperty);
    set => SetValue(InkProperty, value);
  }

  public Brush QuietInk
  {
    get => (Brush)GetValue(QuietInkProperty);
    set => SetValue(QuietInkProperty, value);
  }

  public Brush Bubble
  {
    get => (Brush)GetValue(BubbleProperty);
    set => SetValue(BubbleProperty, value);
  }

  public Brush BubbleEdge
  {
    get => (Brush)GetValue(BubbleEdgeProperty);
    set => SetValue(BubbleEdgeProperty, value);
  }

  /// <summary>Haut de l'échelle, qui commence toujours à zéro.</summary>
  public double Maximum { get; set; } = 100;

  /// <summary>Seuil à ne pas dépasser. Son nom est dans la légende : écrit sur la ligne, il croiserait les courbes.</summary>
  public double? Limit { get; set; }

  /// <summary>Écriture d'une valeur, unité comprise.</summary>
  public Func<double, string> Write { get; set; } = Format.Percent;

  /// <summary>Mesures, de la plus ancienne à la plus récente.</summary>
  public void Show(IReadOnlyList<Reading> readings)
  {
    this.readings = readings;
    InvalidateVisual();
  }

  // ----- Dessin -----

  protected override void OnRender(DrawingContext drawing)
  {
    // Fond transparent, mais présent : la souris compte aussi entre les traits.
    drawing.DrawRectangle(Brushes.Transparent, null, new Rect(RenderSize));
    var plot = new Rect(Left, Top, Math.Max(ActualWidth - Left, 0), Math.Max(ActualHeight - Top - Bottom, 0));
    if (plot.Width < 100 || plot.Height < 40) return;
    DrawScale(drawing, plot);
    if (readings.Count > 0)
    {
      DrawLine(drawing, plot, reading => reading.Whole, Muted, wash: false);
      DrawLine(drawing, plot, reading => reading.Own, Accent, wash: true);
    }
    if (Limit is { } limit) DrawLimit(drawing, plot, limit);
    if (Picked() is { } reading) DrawPicked(drawing, plot, reading);
  }

  void DrawScale(DrawingContext drawing, Rect plot)
  {
    foreach (var part in (double[])[0, 0.5, 1])
    {
      var y = Math.Round(plot.Bottom - part * plot.Height) + 0.5;
      drawing.DrawLine(new Pen(Grid, 1), new Point(plot.Left, y), new Point(plot.Right, y));
      // Zéro n'a pas d'unité : « 0 Mo » jurerait sous « 8 Go ».
      var text = Text(part == 0 ? "0" : Write(part * Maximum), QuietInk);
      drawing.DrawText(text, new Point(plot.Left - 10 - text.Width, y - text.Height / 2));
    }
    foreach (var (part, name) in (ReadOnlySpan<(double, string)>)[(0, Say("il y a 10 min", "10 min ago")), (0.5, "5 min"), (1, Say("maintenant", "now"))])
    {
      var text = Text(name, QuietInk);
      drawing.DrawText(text, new Point(plot.Left + part * (plot.Width - text.Width), plot.Bottom + 6));
    }
  }

  void DrawLine(DrawingContext drawing, Rect plot, Func<Reading, double> value, Brush brush, bool wash)
  {
    var (line, area) = (new StreamGeometry(), new StreamGeometry());
    using (var stroke = line.Open())
    using (var fill = area.Open())
    {
      foreach (var run in Runs())
      {
        var points = run.ConvertAll(reading => Place(plot, reading.Time, value(reading)));
        stroke.BeginFigure(points[0], isFilled: false, isClosed: false);
        stroke.PolyLineTo(points, isStroked: true, isSmoothJoin: true);
        fill.BeginFigure(new Point(points[0].X, plot.Bottom), isFilled: true, isClosed: true);
        fill.PolyLineTo([.. points, new Point(points[^1].X, plot.Bottom)], isStroked: false, isSmoothJoin: false);
      }
    }
    if (wash)
    {
      drawing.PushOpacity(0.12);
      drawing.DrawGeometry(brush, null, area);
      drawing.Pop();
    }
    var pen = new Pen(brush, 2) { LineJoin = PenLineJoin.Round, StartLineCap = PenLineCap.Round, EndLineCap = PenLineCap.Round };
    drawing.DrawGeometry(null, pen, line);
  }

  void DrawLimit(DrawingContext drawing, Rect plot, double value)
  {
    // Mêmes pointillés que `LimitKey`, dans la légende.
    var pen = new Pen(QuietInk, 1.5) { DashStyle = new DashStyle([4, 8.0 / 3], 0), DashCap = PenLineCap.Flat };
    var y = Place(plot, default, value).Y;
    drawing.DrawLine(pen, new Point(plot.Left, y), new Point(plot.Right, y));
  }

  void DrawPicked(DrawingContext drawing, Rect plot, Reading reading)
  {
    var x = Place(plot, reading.Time, 0).X;
    drawing.DrawLine(new Pen(QuietInk, 1), new Point(x, plot.Top), new Point(x, plot.Bottom));
    foreach (var (value, brush) in (ReadOnlySpan<(double, Brush)>)[(reading.Whole, Muted), (reading.Own, Accent)])
    {
      drawing.DrawEllipse(brush, new Pen(Bubble, 2), Place(plot, reading.Time, value), 5, 5);
    }
    var time = Text(reading.Time.ToString("HH:mm:ss"), QuietInk);
    var rows = new[] { (Name: "Immich", Value: reading.Own, Brush: Accent), (Name: Whole, Value: reading.Whole, Brush: Muted) };
    var texts = Array.ConvertAll(rows, row => (Value: Text(Write(row.Value), Ink, bold: true), Name: Text(row.Name, QuietInk), row.Brush));
    var widest = texts.Max(row => row.Value.Width);
    var size = new Size(42 + widest + 8 + texts.Max(row => row.Name.Width), 20 + time.Height + texts.Sum(row => row.Name.Height + 4));
    var left = x + 12 + size.Width <= plot.Right ? x + 12 : Math.Max(x - 12 - size.Width, 0);
    drawing.DrawRoundedRectangle(Bubble, new Pen(BubbleEdge, 1), new Rect(new Point(left, plot.Top), size), 12, 12);
    var top = plot.Top + 10;
    drawing.DrawText(time, new Point(left + 12, top));
    top += time.Height + 4;
    foreach (var (value, name, brush) in texts)
    {
      var middle = top + name.Height / 2;
      drawing.DrawLine(new Pen(brush, 2), new Point(left + 12, middle), new Point(left + 24, middle));
      drawing.DrawText(value, new Point(left + 32, top));
      drawing.DrawText(name, new Point(left + 32 + widest + 8, top));
      top += name.Height + 4;
    }
  }

  /// <summary>Mesures qui se suivent sans interruption.</summary>
  IEnumerable<List<Reading>> Runs()
  {
    var run = new List<Reading>();
    foreach (var reading in readings.Where(reading => Last - reading.Time <= Span))
    {
      if (run.Count > 0 && reading.Time - run[^1].Time > Hole)
      {
        yield return run;
        run = [];
      }
      run.Add(reading);
    }
    if (run.Count > 0) yield return run;
  }

  /// Instant le plus récent : le bord droit.
  DateTime Last => readings.Count > 0 ? readings[^1].Time : default;

  static string Whole => Say("Toute la machine", "Whole computer");

  Point Place(Rect plot, DateTime time, double value) =>
    new(plot.Right - (Last - time) / Span * plot.Width, plot.Bottom - Math.Clamp(value / Maximum, 0, 1) * plot.Height);

  FormattedText Text(string text, Brush brush, bool bold = false)
  {
    var weight = bold ? FontWeights.SemiBold : FontWeights.Normal;
    var typeface = new Typeface(TextElement.GetFontFamily(this), FontStyles.Normal, weight, FontStretches.Normal);
    return new FormattedText(text, Culture, FlowDirection.LeftToRight, typeface, 12, brush, VisualTreeHelper.GetDpi(this).PixelsPerDip);
  }

  // ----- Lecture d'un instant -----

  Reading? Picked() => picked is { } time && readings.Count > 0 ? readings.MinBy(reading => (reading.Time - time).Duration()) : null;

  void Pick(DateTime? time)
  {
    picked = time;
    InvalidateVisual();
  }

  protected override void OnMouseMove(MouseEventArgs e)
  {
    base.OnMouseMove(e);
    if (readings.Count == 0) return;
    var part = (e.GetPosition(this).X - Left) / Math.Max(ActualWidth - Left, 1);
    Pick(Last - Span * (1 - Math.Clamp(part, 0, 1)));
  }

  protected override void OnMouseLeave(MouseEventArgs e)
  {
    base.OnMouseLeave(e);
    Pick(null);
  }

  protected override void OnKeyDown(KeyEventArgs e)
  {
    base.OnKeyDown(e);
    var step = e.Key switch { Key.Left => -1, Key.Right => 1, _ => 0 };
    if (step == 0 || readings.Count == 0) return;
    e.Handled = true;
    var index = Picked() is { } current ? readings.ToList().IndexOf(current) + step : readings.Count - 1;
    Pick(readings[Math.Clamp(index, 0, readings.Count - 1)].Time);
    UIElementAutomationPeer.FromElement(this)?.RaiseAutomationEvent(AutomationEvents.LiveRegionChanged);
  }

  protected override void OnLostKeyboardFocus(KeyboardFocusChangedEventArgs e)
  {
    base.OnLostKeyboardFocus(e);
    Pick(null);
  }

  protected override AutomationPeer OnCreateAutomationPeer() => new SpokenPeer(this, Words);

  string Words()
  {
    var name = AutomationProperties.GetName(this);
    if (readings.Count == 0) return name;
    var reading = Picked() ?? readings[^1];
    return $"{name}. {reading.Time:HH:mm:ss}, Immich {Write(reading.Own)}, {Whole} {Write(reading.Whole)}.";
  }
}
