using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Animation;
using System.Windows.Shapes;
using System.Windows.Threading;
using WindowsEdition.Panel.Controls;
using WindowsEdition.Panel.Pages;

namespace WindowsEdition.Panel;

/// <summary>Single window: the pages on the left, the one being read on the right, questions on top.</summary>
public sealed partial class MainWindow : Window, IShell
{
  /// Between two readings of the status: during a start or a stop, each step has to be seen.
  static readonly TimeSpan Calm = TimeSpan.FromSeconds(2), Moving = TimeSpan.FromMilliseconds(300);

  readonly DispatcherTimer clock = new() { Interval = Calm };

  /// In the order of `Section`, created at their first visit.
  Lazy<PageBase>[] pages;

  PageBase? page;

  /// Language of the pages created.
  Tongue spoken = Now.Tongue;

  /// Settings shown by the page.
  Settings filled = new();

  /// Last event shown without a question covering it, and last one the user has read and closed.
  Notice? told, read;

  public MainWindow(Place place, Session session, string publisher = Product.PublisherKey)
  {
    (Place, Session, Publisher) = (place, session, publisher);
    InitializeComponent();
    pages = Create();
    News.Closed += (_, _) => read = Session.Status?.Notice;
    Session.Refreshed += Reflect;
    clock.Tick += async (_, _) => await Session.Refresh();
    Loaded += (_, _) => Follow();
    StateChanged += (_, _) => Follow();
    Closed += (_, _) => clock.Stop();
  }

  public Place Place { get; }

  public Session Session { get; }

  public string Publisher { get; }

  /// A question is open.
  bool Asking => Layers.Children.OfType<Dialog>().Any();

  public void Report(string? problem) => Problem.Say(problem);

  public void Go(Section section) => Navigation.SelectedIndex = (int)section;

  public async Task<bool> Ask(Dialog dialog)
  {
    var before = Keyboard.FocusedElement;
    Layers.Children.Add(dialog);
    try
    {
      return await dialog.Answer;
    }
    finally
    {
      Layers.Children.Remove(dialog);
      before?.Focus();
    }
  }

  /// <summary>Comes back in front of the other windows.</summary>
  public void ComeForward()
  {
    if (WindowState == WindowState.Minimized) SystemCommands.RestoreWindow(this);
    Activate();
  }

  Lazy<PageBase>[] Create() =>
  [
    new(() => new HomePage { Shell = this }),
    new(() => new ResourcesPage { Shell = this }),
    new(() => new SharingPage { Shell = this }),
    new(() => new BackupsPage { Shell = this }),
    new(() => new UpdatesPage { Shell = this }),
    new(() => new LogsPage { Shell = this }),
    new(() => new NotesPage { Shell = this }),
    new(() => new OptionsPage { Shell = this }),
  ];

  /// <summary>Follows the status while the window is visible; minimized, it no longer asks for anything.</summary>
  async void Follow()
  {
    clock.IsEnabled = WindowState != WindowState.Minimized;
    if (clock.IsEnabled) await Session.Refresh();
  }

  void Reflect()
  {
    var status = Session.Status;
    var pace = status is { IsMoving: true } ? Moving : Calm;
    if (clock.Interval != pace) clock.Interval = pace;
    if (status is not null) Speak(status.Language);
    var back = !Navigation.IsEnabled && status is not null;
    Navigation.IsEnabled = status is not null;
    Scroll.Visibility = status is null ? Visibility.Collapsed : Visibility.Visible;
    Absent.Visibility = status is null ? Visibility.Visible : Visibility.Collapsed;
    Waiting.Shown = status is { RestartNeeded: true };
    var (word, light) = status?.Mood ?? (Say("Fermé", "Closed"), "SystemFillColorNeutralBrush");
    Mood.Text = word;
    Light.SetResourceReference(Shape.FillProperty, light);
    Tell(status?.Notice);
    if (status is null) return;
    if (page is null) Go(Section.Home);
    else if (back) page.Open();
    else if (filled != Session.Settings) page.Fill(Session.Settings);
    filled = Session.Settings;
    page?.Show(status);
  }

  /// <summary>
  /// Follows the language of the host. Pages already made hold texts of the other one: they are made again, but not under
  /// a question that is still open and belongs to one of them.
  /// </summary>
  void Speak(Tongue tongue)
  {
    if (tongue == spoken || Asking) return;
    spoken = tongue;
    Use(tongue);
    Language = XmlLanguage.GetLanguage(Culture.IetfLanguageTag);
    // Written in the other language, and already seen.
    if (News.Shown) read = told;
    foreach (var made in pages.Where(made => made.IsValueCreated)) made.Value.Leave();
    pages = Create();
    if (page is null) return;
    Display();
    page.MoveFocus(new TraversalRequest(FocusNavigationDirection.First));
  }

  /// <summary>Shows the last event, until the user closes it or it is more than a day old.</summary>
  void Tell(Notice? notice)
  {
    if (notice == read || Format.Parse(notice?.Date) is not { } date || date < DateTime.Now.AddDays(-1))
    {
      News.Shown = false;
      return;
    }
    if (!Asking) told = notice;
    (News.Tone, News.Title, News.Text) = (notice!.Good ? Tone.Good : Tone.Warning, Format.Capital(Format.Date(date)), notice.Text);
    News.Shown = true;
  }

  void Navigated(object sender, SelectionChangedEventArgs e)
  {
    if (Navigation.SelectedIndex < 0) return;
    Display();
    Enter(Host);
  }

  /// <summary>Brings up the page chosen on the left.</summary>
  void Display()
  {
    page = pages[Navigation.SelectedIndex].Value;
    Heading.Text = page.Title;
    Scroll.VerticalScrollBarVisibility = page.Fills ? ScrollBarVisibility.Disabled : ScrollBarVisibility.Auto;
    Scroll.ScrollToTop();
    Host.Child = page;
    Report(null);
    page.Open();
    if (Session.Status is { } status) page.Show(status);
  }

  /// <summary>Discreet entrance of the page, unless the user has turned off Windows animations.</summary>
  static void Enter(UIElement element)
  {
    if (!SystemParameters.ClientAreaAnimation) return;
    var length = TimeSpan.FromMilliseconds(180);
    var shift = new TranslateTransform();
    element.RenderTransform = shift;
    element.BeginAnimation(OpacityProperty, new DoubleAnimation(0, 1, length));
    shift.BeginAnimation(TranslateTransform.YProperty, new DoubleAnimation(14, 0, length) { EasingFunction = new CubicEase() });
  }

  void Restart(object sender, RoutedEventArgs e) => Attempt(sender, () => Session.Order("restart"));

  void Launch(object sender, RoutedEventArgs e) => Attempt(sender, async () =>
  {
    Place.Launch();
    for (var tries = 0; Session.Status is null && tries < 30; tries++)
    {
      await Task.Delay(500);
      await Session.Refresh();
    }
  });

  async void Attempt(object source, Func<Task> action)
  {
    var button = (Button)source;
    button.IsEnabled = false;
    Report(null);
    try
    {
      await action();
    }
    catch (Exception error)
    {
      Report(Format.Sentence(error.Message));
    }
    button.IsEnabled = true;
  }
}