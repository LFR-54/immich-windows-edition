using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Peers;
using System.Windows.Automation.Provider;
using System.Windows.Controls;
using System.Windows.Controls.Primitives;
using System.Windows.Input;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using WindowsEdition.Panel;
using WindowsEdition.Panel.Controls;
using WindowsEdition.Panel.Pages;
using Process = System.Diagnostics.Process;
using ProcessStartInfo = System.Diagnostics.ProcessStartInfo;
using static PanelTest.Program;
using static WindowsEdition.Panel.Speech;

namespace PanelTest;

/// <summary>Opens the real panel off screen, uses it like a user and photographs what it shows.</summary>
sealed class Captures(string folder, string? theme)
{
  static readonly (ThemeMode Mode, string Name)[] Themes = [(ThemeMode.Light, Say("clair", "light")), (ThemeMode.Dark, Say("sombre", "dark"))];

  /// Words that give a language away. Each set leaves out what is written the same way in the other.
  static readonly Regex
    FrenchWords = new(@"[àâçéèêëîïôûùœ«»]|\b(le|la|les|des|du|une|et|est|dans|avec|pour|sur|vous|votre|ouvrir|depuis|aucune?)\b", RegexOptions.IgnoreCase),
    EnglishWords = new(@"\b(the|of|and|with|your|you|is|are|open|save|start|stop|none|from|this|computer|backup|settings|updates?)\b", RegexOptions.IgnoreCase);

  /// Texts that do not have the size of their frame, all captures together.
  readonly SortedSet<string> misfits = [];

  /// Texts left in the other language, and spaces that do not follow the rule.
  readonly SortedSet<string> strangers = [], gaps = [];

  /// Buttons of a row that a screen reader would read without saying what they refer to, and figures cut off.
  readonly SortedSet<string> mute = [], cut = [];

  /// What can be clicked without showing the hand, and uneven margins around the main block.
  readonly SortedSet<string> arrows = [], edges = [];

  /// Signs the updates of the test, in place of the publisher.
  readonly ECDsa key = ECDsa.Create(ECCurve.NamedCurves.nistP256);

  static readonly bool English = Speech.Now.Tongue == Tongue.En;

  MainWindow window = null!;

  // ----- Parcours -----

  /// <summary>Every page of a real installation, without touching anything.</summary>
  public async Task Visit(Place place)
  {
    await Show(place, new PipeHost(place.Instance));
    foreach (var section in Enum.GetValues<Section>())
    {
      await Go(section);
      Check($"page {section}", Bar("Problem") is null, Bar("Problem"));
      await Save($"vrai-{(int)section + 1}-{section}");
    }
    CheckTexts();
    window.Close();
  }

  public async Task Run(string? chosen)
  {
    if (Directory.Exists(chosen)) throw new IOException($"{chosen} already exists");
    var data = chosen is null ? Directory.CreateTempSubdirectory("iwe-panneau-").FullName : Directory.CreateDirectory(chosen).FullName;
    try
    {
      Directory.CreateDirectory(Path.Combine(data, "tmp", "installateur"));
      File.WriteAllBytes(Path.Combine(data, "tmp", "installateur", "ancien.exe"), new byte[10]);
      var host = new FakeHost();
      await Show(new Place(@"C:\Users\essai\AppData\Local\Programs\Immich Windows Edition", data, "vitrine-essai"), host);
      await Home(host);
      await Resources(host);
      await Sharing(host);
      await Backups(host);
      await Updates(host, data);
      await Notes();
      await Others(host);
      await Language(host);
      await Absent(host);
      CheckTexts();
      window.Close();
    }
    finally
    {
      Directory.Delete(data, true);
    }
  }

  async Task Home(FakeHost host)
  {
    Check("home page open by itself", Page is HomePage && Text("State") == Say("Immich est en marche", "Immich is running"), Text("State"));
    await Save("1-home");
    CheckHome();

    var before = host.Status.DeepClone().AsObject();
    void Change(string changes)
    {
      foreach (var (name, value) in JsonNode.Parse(changes)!.AsObject().ToList()) host.Status[name] = value?.DeepClone();
    }
    Change($$"""{"phase":"starting","message":"{{Say("changement de version, sauvegarde de la base", "changing version, backing up the database")}}","setupNeeded":true,"addresses":[],"publicUrl":"","components":[]}""");
    await Settle(2200);
    Check("home page follows the status without being asked", Text("State") == Say("Immich démarre", "Immich is starting") && Text("Detail").StartsWith(Say("Changement de version", "Changing version")), Text("Detail"));
    await Save("1-home-starting");
    Change($$$"""{"phase":"failed","message":"{{{Say("le port 2283 est déjà pris par un autre programme", "port 2283 is already used by another program")}}}","setupNeeded":false,"backup":{"running":false,"last":null,"error":"{{{Say("disque plein", "drive full")}}}"}}""");
    host.Status["notice"] = new JsonObject
    {
      ["date"] = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss"),
      ["good"] = false,
      ["text"] = Say("Le passage à la version 4.0.2.1 a échoué : délai dépassé. La version 4.0.1.3 est revenue avec vos données.", "Switching to version 4.0.2.1 failed: timed out. Version 4.0.1.3 is back with your data."),
    };
    await window.Session.Refresh();
    Check("home page tells the failure and offers the logs", Text("Detail").Contains("2283") && Seen("LogsButton") && Seen("StartButton") && !Seen("StopButton"));
    await Save("1-home-failure");
    host.Status["notice"] = null;
    Change("""{"phase":"stopped","message":"","backup":{"running":false,"last":null,"error":null}}""");
    await window.Session.Refresh();
    Check("stopped: the version, and no sentence", Text("Detail") == $"Version {FakeHost.Installed}" && Seen("StartButton") && !Seen("OpenButton") && !Seen("Live"), Text("Detail"));
    await Save("1-home-stopped");
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    Change("""
      {
        "queues":{"active":2,"waiting":0,"failed":0}, "backup":{"running":false,"last":"2025-09-23 03:30:00","error":null}, "available":"4.0.2.1",
        "copy":{"running":true,"last":null,"files":12,"bytes":1288490188,"error":null}, "disks":[{"name":"C:","freeMb":4915,"totalMb":256000}]
      }
      """);
    await window.Session.Refresh();
    var (work, last) = (Find<Tile>("Work"), Find<Tile>("LastBackup"));
    Check("home page: jobs under way are not 'waiting'", work.Value == "2" && work.Note == Say("en cours", "in progress"), $"{work.Value} {work.Note}");
    Check("home page: an old backup gives its year", last.Note == Say("2025, à 03:30", "2025, at 03:30"), $"{last.Value}, {last.Note}");
    var (room, copy) = (Find<Tile>("Room"), Find<Tile>("LastCopy"));
    Check("home page: the free space of a single drive", room.Value == Say("4,8 Go", "4.8 GB") && room.Note == Say("Disque C", "Drive C"), $"{room.Value} {room.Note}");
    Check("home page: the copy under way and what it has added", copy.Value == Say("En cours", "Running") && copy.Note == Say("1,2 Go", "1.2 GB"), $"{copy.Value} {copy.Note}");
    Check("home page: a new version is announced", Bar("UpdateBar") == Say("Immich 4.0.2.1 est disponible.", "Immich 4.0.2.1 is available."), Bar("UpdateBar"));
    window.Width = 1100;
    await Save("1-home-old-backup");
    window.Width = 1140;
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    Change("""{"addresses":[],"publicUrl":""}""");
    await window.Session.Refresh();
    var closed = All<Button>(Find<Addresses>("Addresses")).Count(button => button.ToolTip as string == Say("Configurer", "Set up"));
    Check("closed ways in: to be set up", closed == 2, closed);
    Check("home page: the fullest drive first", room.Value == Say("21 Go", "21 GB") && room.Note == Say("Disque A, 64 Go sur C", "Drive A, 64 GB on C") && Bar("UpdateBar") is null, $"{room.Value} {room.Note}");
    await Save("1-home-alone");
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    var missing = Say("Les visages et la recherche par contenu demandent Microsoft Visual C++ (x64), qui manque ou ne se charge pas.", "Faces and smart search need Microsoft Visual C++ (x64), which is missing or does not load.");
    Change($$$"""{"mlProblem":"{{{missing}}}","mlRuntimeMissing":true,"queues":{"active":0,"waiting":0,"failed":0}}""");
    await window.Session.Refresh();
    await Settle();
    Check("home page: Visual C++ absent, its download is offered", Bar("RecognitionBar") == missing && Seen("RuntimeButton") && !Seen("ResourcesButton"), Bar("RecognitionBar"));
    await Save("1-home-no-visual");
    Change("""{"mlProblem":"memory","mlRuntimeMissing":false}""");
    await window.Session.Refresh();
    Check("home page: for another cause, the resources", !Seen("RuntimeButton") && Seen("ResourcesButton"));
    Change("""{"mlProblem":null}""");
    await window.Session.Refresh();
    await Save("1-home-quiet");
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    await window.Session.Refresh();
  }

  async Task Resources(FakeHost host)
  {
    await Go(Section.Resources);
    await Save("2-resources");
    var slider = All<Slider>(Find<Dial>("Cap")).Single();
    (slider.Value, slider.Value) = (30, 40);
    await Settle(700);
    Check("slider: saved only once, when released", Orders(host) is [var saved] && Same(saved, """{"cmd":"save","settings":{"limits":{"cpuPercent":40}}}"""));
    Find<Switch>("Window").IsChecked = true;
    await Settle();
    Check("time range offered at night", Orders(host) is [var night] && Same(night, """{"cmd":"save","settings":{"limits":{"window":["22:00","07:00"]}}}""") && Seen("Hours"));
    var refusal = Say("Les traitements ont besoin d'au moins 1024 Mo.", "Background work needs at least 1024 MB.");
    host.Refusals["save"] = refusal;
    Find<Switch>("Recognition").IsChecked = false;
    await Settle();
    Check("setting refused: the reason is shown, the switch goes back", Find<Switch>("Recognition").On && Bar("Problem") == refusal, Bar("Problem"));
    host.Refusals.Clear();
    Click("HourButton");
    await Settle();
    Check("one-hour pause", Orders(host) is [var pause] && Same(pause, """{"cmd":"pause","minutes":60}"""));
  }

  async Task Sharing(FakeHost host)
  {
    host.Status["lanBlocked"] = true;
    await window.Session.Refresh();
    await Go(Section.Sharing);
    await Save("3-sharing-blocked");
    host.Status["lanBlocked"] = false;
    await window.Session.Refresh();
    await Save("3-sharing");
    var sites = All<Button>().Select(button => button.Tag as string).Where(site => site is not null).ToList();
    Check("partage : liens en https seulement", sites.Count == 5 && sites.TrueForAll(site => site!.StartsWith("https://")), string.Join(" ", sites));
    Check("sharing: the command to copy has the port", Find<CopyButton>("CopyTailscale").Text() == "tailscale serve --bg 2283", Find<CopyButton>("CopyTailscale").Text());
    Find<TextBox>("PublicUrl").Text = "https://nouvelle.exemple.fr ";
    Click("Keep");
    await Settle();
    Check("public address saved", Orders(host) is [var saved] && Same(saved, """{"cmd":"save","settings":{"web":{"publicUrl":"https://nouvelle.exemple.fr"}}}""") && !Find<Button>("Keep").IsEnabled);
  }

  async Task Backups(FakeHost host)
  {
    await Go(Section.Backups);
    Check("copy: without a folder, nothing to start", !Find<Button>("CopyButton").IsEnabled && !Find<Setting>("DailyCopyRow").IsEnabled && !Seen("TargetButton") && !Find<Switch>("DailyCopy").On);
    await Save("4-backups-no-copy");
    ((BackupsPage)Page).SaveTarget(@"W:\Immich");
    await Settle();
    Check("copy: the first folder chosen turns it on", Orders(host) is [var chosen] && Same(chosen, """{"cmd":"save","settings":{"copy":{"folder":"W:\\Immich","daily":true}}}""") && Find<Switch>("DailyCopy").On && Seen("TargetButton"));
    ((BackupsPage)Page).SaveTarget(@"W:\Photos");
    await Settle();
    Check("copy: another folder only changes the place", Orders(host) is [var moved] && Same(moved, """{"cmd":"save","settings":{"copy":{"folder":"W:\\Photos"}}}""") && Find<Setting>("TargetRow").Note == @"W:\Photos");
    var done = Find<Setting>("CopyRow").Note;
    Check("copy: the last one, and what it added", done?.EndsWith(Say(", 124 fichiers, 3,2 Go", ", 124 files, 3.2 GB")) == true, done);
    await Save("4-backups");
    Click("CopyButton");
    host.Status["copy"] = JsonNode.Parse("""{"running":true,"last":null,"files":1,"bytes":52428800,"error":null}""");
    await window.Session.Refresh();
    Check("copy: started, then under way", Orders(host) is [var copy] && Same(copy, """{"cmd":"copy"}""") && Find<Setting>("CopyRow").Note == Say("En cours, 1 fichier, 50 Mo", "Running, 1 file, 50 MB") && !Seen("CopyButton"), Find<Setting>("CopyRow").Note);
    await Save("4-backups-copy");
    Click("StopButton");
    host.Status["copy"] = JsonNode.Parse($$"""{"running":false,"last":null,"files":0,"bytes":0,"error":"{{Say("W: est introuvable", "W: cannot be found")}}"}""");
    await window.Session.Refresh();
    Check("copy: stopped, and its failure is told", Orders(host) is [var stop] && Same(stop, """{"cmd":"copy-stop"}""") && Bar("Missing") == Say("W: est introuvable.", "W: cannot be found.") && Seen("CopyButton"), Bar("Missing"));
    await Save("4-backups-copy-failed");
    await Go(Section.Home);
    Check("copy: its failure shows on the home page too", Bar("BackupBar")?.Contains(Say("incomplète", "incomplete")) == true, Bar("BackupBar"));
    host.Status["copy"]!["error"] = null;
    var last = host.Status["backup"]!["last"]!.DeepClone();
    host.Status["backup"]!["last"] = null;
    await window.Session.Save(new { backup = new { daily = false } });
    await window.Session.Refresh();
    var (backupNote, copyNote) = (Find<Tile>("LastBackup").Note, Find<Tile>("LastCopy").Note);
    Check("home page: the daily copy, even on its own, tells its time", backupNote == Say("Sauvegarde quotidienne désactivée", "Daily backup is off") && copyNote == Say("Chaque jour à 03:30", "Every day at 03:30"), $"{backupNote}, {copyNote}");
    await Go(Section.Backups);
    Check("daily copy on its own: its time can still be chosen", Seen("Time") && !Seen("KeepRow") && Find<Setting>("DailyCopyRow").Note == Say("À 03:30", "At 03:30"), Find<Setting>("DailyCopyRow").Note);
    await Save("4-backups-copy-alone");
    host.Status["backup"]!["last"] = last;
    await window.Session.Save(new { backup = new { daily = true } });
    await window.Session.Refresh();
    await Settle();
    Orders(host);
    var items = Find<StackPanel>("Items").Children.OfType<Setting>().ToList();
    Check("backups listed", items.Count == 3 && items[2].Header as string == Say("Le 1er mai 2025 à 14:02", "May 1, 2025 at 14:02"), items[2].Header);

    // Its menu, once open, inherits it: an icon font would only show squares there.
    var font = All<MenuButton>(items[1]).Single().FontFamily.Source;
    Check("the menu of a backup is written in letters", font.StartsWith("Segoe UI"), font);

    Click(All<Button>(items[1]).First());
    await Settle();
    var dialog = Asked!;
    await Save("4-backups-restore");
    var boxes = All<CheckBox>(dialog).ToList();
    Toggle(boxes[0]);
    Check("restore: nothing checked, nothing to do", !dialog.Ready);
    Toggle(boxes[1]);
    await dialog.Act();
    await Settle();
    Check("settings alone restored, then back to the home page", Page is HomePage && Orders(host) is [var restored] && Same(restored, """{"cmd":"restore","name":"b","database":false,"settings":true}"""));

    host.Status["blockedRestore"] = "b";
    await window.Session.Refresh();
    await Go(Section.Backups);
    await Save("4-backups-blocked");
    Click(All<Button>(Find<InfoBar>("Refused")).First(button => button.Content as string == Say("Renoncer", "Cancel restore")));
    await Settle();
    Check("blocked restore: one can give up", Orders(host) is [var given] && Same(given, """{"cmd":"restore-cancel"}"""));
    host.Status["blockedRestore"] = null;
  }

  async Task Updates(FakeHost host, string data)
  {
    // A real source, signed: first with nothing new, then with a version to install. The project's own is on the
    // Internet: the test chooses its source before opening the page.
    var source = Directory.CreateDirectory(Path.Combine(data, "source")).FullName;
    Publish(source, FakeHost.Installed, @"C:\Windows\System32\where.exe");
    if (Product.Feed.Length > 0) await window.Session.Save(new { update = new { feed = source } });
    Orders(host);
    await Go(Section.Updates);
    Check("updates: the old installer is erased", !Directory.Exists(Path.Combine(data, "tmp", "installateur")));
    if (Product.Feed.Length == 0) Check("updates: built without an address, the panel looks for nothing", Text("State") == $"Immich {FakeHost.Installed}" && !Seen("SearchButton") && !Seen("Offer") && !Seen("DailyRow"), Text("State"));
    Find<Switch>("Daily").IsChecked = false;
    await Settle();
    Check("updates: the daily search can be turned off", Orders(host) is [var off] && Same(off, """{"cmd":"save","settings":{"update":{"check":false}}}"""));

    await window.Session.Save(new { update = new { feed = source, check = true } });
    await Settle();
    Orders(host);
    Check("updates: up to date", Text("State") == Say("Vous êtes à jour", "You're up to date") && Text("Detail").Contains(Format.Day(DateTime.Now)) && Seen("DailyRow") && !Seen("Offer"), $"{Text("State")}, {Text("Detail")}");
    await Save("5-updates");
    Publish(source, "9.9.9.1", null);
    Click("SearchButton");
    await Settle();
    Check("updates: a new version is offered", Seen("Offer") && Find<Setting>("Found").Header is "Immich 9.9.9.1" && Seen("InstallButton"), Text("State"));
    await Save("5-updates-available");
    Click("InstallButton");
    await Settle(60);
    var going = Seen("Transfer") && !Seen("InstallButton") && !Find<Button>("SearchButton").IsEnabled;
    Click("CancelButton");
    await Settle();
    var workshop = Path.Combine(data, "tmp", "installateur");
    var left = Received(workshop);
    Check("updates: a download can be given up, nothing is left", going && Seen("InstallButton") && !Seen("Transfer") && left == 0 && Bar("Problem") is null, $"{left} file(s), {Bar("Problem")}");
    Publish(source, "9.9.9.1", @"C:\Windows\System32\where.exe");
    Click("SearchButton");
    await Settle();
    Click("InstallButton");
    await Settle(1500);
    Check("updates: the installer received is started", Bar("Problem") is null && Received(workshop) == 1, Bar("Problem"));
    File.Delete(Path.Combine(source, "latest.json"));
    Click("SearchButton");
    await Settle();
    Check("updates: a search that fails is told", Text("State") == Say("Recherche impossible", "Couldn't check for updates"), Text("Detail"));
    await Save("5-updates-failed");
    await Interrupt(host, source, workshop);

    // Recorded as 4.0.1-2, it is written 4.0.1.2, and is asked for under the name it has.
    var note = Find<Setting>("PreviousRow").Note;
    Click("BackButton");
    await Settle();
    Check("previous version: its number is written like the others", note == "Immich 4.0.1.2" && Asked!.Title!.Contains("Immich 4.0.1.2"), $"{note}, {Asked!.Title}");
    await Save("5-updates-back");
    await Asked!.Act();
    await Settle();
    Check("back to the previous version, then to the home page", Page is HomePage && Orders(host) is [var back] && Same(back, """{"cmd":"update","version":"4.0.1-2"}"""));
  }

  /// <summary>A silent source, a page left, a language changed: nothing late must count.</summary>
  async Task Interrupt(FakeHost host, string source, string workshop)
  {
    // Accepts connections, and never answers.
    using var silent = new TcpListener(IPAddress.Loopback, 0);
    silent.Start();
    var nowhere = $"https://127.0.0.1:{((IPEndPoint)silent.LocalEndpoint).Port}";
    Task Follow(string feed) => window.Session.Save(new { update = new { feed } });

    Publish(source, FakeHost.Installed, @"C:\Windows\System32\where.exe");
    await Follow(nowhere);
    await Settle();
    var waiting = !Find<Button>("SearchButton").IsEnabled;
    await Follow(source);
    await Settle();
    silent.Stop();
    await Settle();
    Check("source changed during a search: the old answer does not count", waiting && Text("State") == Say("Vous êtes à jour", "You're up to date"), Text("State"));
    Orders(host);

    // It is not a program: starting it shows, since Windows refuses.
    var text = Path.Combine(source, "texte");
    File.WriteAllText(text, "essai");
    Publish(source, "9.9.9.1", text);
    Click("SearchButton");
    await Settle();
    Click("InstallButton");
    window.Go(Section.Notes);
    await Settle(900);
    Check("page left during the download: nothing starts", Bar("Problem") is null && Received(workshop) == 1, Bar("Problem"));
    await Go(Section.Updates);
    var button = Find<Button>("InstallButton");
    Check("back on the page: the installer is waiting", button.IsVisible && button.Content as string == Say("Installer", "Install") && Received(workshop) == 1, button.Content);
    await Save("5-updates-ready");
    Click(button);
    await Settle();
    Check("back on the page: it starts with one click, without being downloaded again", Bar("Problem")?.StartsWith(Say("L'installateur ne se lance pas", "The installer does not start")) == true && Received(workshop) == 1, Bar("Problem"));

    Publish(source, "9.9.9.2", null);
    Click("SearchButton");
    await Settle();
    Click("InstallButton");
    await Settle(60);
    var going = Seen("Transfer");
    var old = Page;
    await window.Session.Save(new { language = English ? "fr" : "en" });
    await Settle();
    Click("InstallButton");
    await Settle(60);
    var again = Page != old && Seen("Transfer") && Bar("Problem") is null;
    Click("CancelButton");
    await Settle();
    Check("language changed during a download: one can start again", going && again && Bar("Problem") is null && Received(workshop) == 0, Bar("Problem"));
    await window.Session.Save(new { language = English ? "en" : "fr" });
    await Settle();

    Click("InstallButton");
    await Settle(60);
    going = Seen("Transfer");
    var other = Directory.CreateDirectory(Path.Combine(source, "elsewhere")).FullName;
    Publish(other, FakeHost.Installed, @"C:\Windows\System32\where.exe");
    await Follow(other);
    await Settle(900);
    var idle = Find<Button>("SearchButton").IsEnabled && Find<Setting>("PreviousRow").IsEnabled && !Seen("Offer");
    Check("source changed during a download: it stops, the page starts afresh", going && idle && Received(workshop) == 0 && Bar("Problem") is null, $"{Received(workshop)} file(s), {Bar("Problem")}");

    var (program, trace) = (Path.Combine(source, "lent.exe"), Path.Combine(source, "lancements"));
    await Build(program, trace);
    Publish(source, "9.9.9.3", program);
    await Follow(source);
    await Settle();
    Click("InstallButton");
    // The status is read again in the middle of the download.
    await window.Session.Refresh();
    // Watched without a break: the next reading of the status would correct the button.
    var idling = false;
    for (var look = 0; look < 35; look++)
    {
      await Settle(20);
      idling |= Seen("InstallButton") && Find<Button>("InstallButton").IsEnabled;
    }
    await window.Session.Save(new { language = English ? "fr" : "en" });
    await Settle();
    var second = Find<Button>("InstallButton");
    var (blocked, launches) = (second.IsVisible && !second.IsEnabled, File.ReadAllText(trace).Length);
    await Settle(2500);
    await window.Session.Refresh();
    Check("language changed during the installation: no second installer", !idling && blocked && launches == 1 && second.IsEnabled, $"{launches} start(s)");
    await window.Session.Save(new { language = English ? "en" : "fr" });
    await Follow("");
    await Settle();
    Orders(host);
  }

  /// <summary>
  /// Makes a program that notes each start in <paramref name="trace"/>, then lasts two seconds. The compiler
  /// is the one every Windows contains.
  /// </summary>
  static async Task Build(string program, string trace)
  {
    var code = Path.ChangeExtension(program, ".cs");
    File.WriteAllText(code, $"class P {{ static void Main() {{ System.IO.File.AppendAllText(@\"{trace}\", \"1\"); System.Threading.Thread.Sleep(2000); }} }}");
    var compiler = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), @"Microsoft.NET\Framework64\v4.0.30319\csc.exe");
    using var process = Process.Start(new ProcessStartInfo(compiler, ["/nologo", "/target:winexe", $"/out:{program}", code]) { UseShellExecute = false, CreateNoWindow = true })!;
    await process.WaitForExitAsync();
    if (process.ExitCode != 0) throw new InvalidOperationException("test program not compiled");
  }

  static int Received(string workshop) => Directory.Exists(workshop) ? Directory.GetFiles(workshop, "*", SearchOption.AllDirectories).Length : 0;

  /// <summary>Places in <paramref name="folder"/> a version signed by this test; without a program, a very large file.</summary>
  void Publish(string folder, string version, string? program)
  {
    var file = $"Immich-Windows-Edition-{version}-x64.exe";
    var path = Path.Combine(folder, file);
    if (program is not null) File.Copy(program, path, true);
    else using (var big = File.Create(path)) big.SetLength(1L << 30);
    var hash = program is null ? "" : Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(path)));
    var release = new Release(version, Say("Corrections et améliorations.", "Fixes and improvements."), file, new FileInfo(path).Length, hash);
    var description = JsonSerializer.SerializeToUtf8Bytes(release, PipeHost.Json);
    File.WriteAllBytes(Path.Combine(folder, "latest.json"), description);
    File.WriteAllBytes(Path.Combine(folder, "latest.json.sig"), key.SignData(description, HashAlgorithmName.SHA256));
  }

  async Task Notes()
  {
    await Go(Section.Notes);
    // These lists are made of templates: they only exist in the visual tree.
    List<string> Read() => [.. Visuals(Page).OfType<TextBlock>().Where(text => text.IsVisible).Select(text => text.Text)];
    // In the order of the versions: what each one shows of its notes.
    int Lines()
    {
      var read = Read();
      return Releases.All.SelectMany(notes => notes.Changes).Count(change => read.Contains(change.Text));
    }
    List<ToggleButton> Folds() => [.. Visuals(Page).OfType<ToggleButton>().Where(fold => fold.DataContext is Shown && fold.IsVisible)];
    RadioButton Choose(string name) => All<RadioButton>().Single(choice => choice.Content as string == name);

    var latest = Releases.All[0];
    var past = Releases.All.Skip(1).ToList();
    var read = Read();
    Check("release notes: the latest in large, the others folded",
      Lines() == latest.Changes.Length && read.Contains($"Version {latest.Version}") && read.Contains(Say("Installée", "Installed")) && past.TrueForAll(notes => read.Contains(notes.Version)), $"{Lines()} notes");
    await Save("9-notes");

    var fold = Folds()[0];
    Check("release notes: each folded version is read aloud", Folds().Select(AutomationProperties.GetName).SequenceEqual(past.Select(notes => $"Version {notes.Version}")), string.Join(", ", Folds().Select(AutomationProperties.GetName)));
    Toggle(fold);
    await Settle();
    Check("release notes: a version unfolds", Lines() == latest.Changes.Length + past[0].Changes.Length, Lines());
    await Save("9-notes-open");
    await Go(Section.Home);
    await Go(Section.Notes);
    Check("release notes: it still is on return", Folds()[0].IsChecked == true && Lines() == latest.Changes.Length + past[0].Changes.Length, Lines());
    Toggle(Folds()[0]);
    await Settle();
    Check("release notes: and folds again", Lines() == latest.Changes.Length, Lines());

    // Without accents or capitals.
    Find<TextBox>("Query").Text = Say("SIGNEES", "SIGNED BY");
    await Settle();
    Check("release notes: search, the result unfolded", Lines() == 1 && Folds() is [{ IsChecked: true }] && Read().Contains("4.0.1.1") && !Seen("Latest"), Lines());
    await Save("9-notes-search");
    Find<TextBox>("Query").Text = "4.0.1.2";
    await Settle();
    Check("release notes: a number gives the whole version", Lines() == Releases.All.Single(notes => notes.Version == "4.0.1.2").Changes.Length, Lines());
    Find<TextBox>("Query").Text = "zzz";
    await Settle();
    Check("release notes: nothing found, and it says so", Lines() == 0 && Seen("Empty") && !Seen("Before") && !Seen("Latest"));
    Find<TextBox>("Query").Text = "";
    ((ISelectionItemProvider)UIElementAutomationPeer.CreatePeerForElement(Choose(Say("Corrections", "Fixes"))).GetPattern(PatternInterface.SelectionItem)).Select();
    await Settle();
    Check("release notes: a single kind, everywhere", Lines() == Releases.All.Sum(notes => notes.Changes.Count(change => change.Sort == Sort.Fixed)) && !Seen("Empty"), Lines());
    await Save("9-notes-fixes");
    Choose(Say("Tout", "All")).IsChecked = true;
    await Settle();
    Check("release notes: everything comes back, folded", Lines() == latest.Changes.Length && Folds().TrueForAll(each => each.IsChecked == false), Lines());
  }

  /// <summary>Toggles as a screen reader would: no click is sent.</summary>
  static void Toggle(ToggleButton button) =>
    ((IToggleProvider)UIElementAutomationPeer.CreatePeerForElement(button).GetPattern(PatternInterface.Toggle)).Toggle();

  /// <summary>Changes the language from the settings, then goes back to that of the test.</summary>
  async Task Language(FakeHost host)
  {
    await Go(Section.Options);
    Check("about: the installed version and that of Immich", Text("Versions") == $"{Product.Name} {FakeHost.Installed}, {Say("avec", "with")} Immich {Releases.All[0].Immich}", Text("Versions"));
    var (mine, other) = English ? ("en", "fr") : ("fr", "en");
    Find<Choice>("Spoken").SelectedIndex = English ? 0 : 1;
    await Settle();
    var menu = ((ListBox)window.FindName("Navigation")).Items.OfType<ListBoxItem>().Select(item => item.Content as string).ToList();
    var turned = Page is OptionsPage && Page.Title == (English ? "Réglages" : "Settings") && menu[0] == (English ? "Accueil" : "Home") && menu[^1] == Page.Title;
    Check("language: the whole window switches without opening again", turned && Orders(host) is [var saved] && Same(saved, $$$"""{"cmd":"save","settings":{"language":"{{{other}}}"}}"""), string.Join(", ", menu));
    var switches = All<Switch>().Select(each => each.Word).Distinct().ToList();
    Check("language: the switches too", switches.TrueForAll(word => English ? word is "Activé" or "Désactivé" : word is "On" or "Off"), string.Join(", ", switches));

    // An event that comes with the change of language has not been read yet.
    void Tell(string words) => host.Status["notice"] = new JsonObject { ["date"] = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss"), ["good"] = true, ["text"] = words };
    Tell("premier");
    await window.Session.Refresh();
    var first = Bar("News");
    Tell("second");
    host.Change(new JsonObject { ["language"] = mine });
    await window.Session.Refresh();
    Check("language: a message that came at the same time is shown", first == "premier" && Bar("News") == "second", $"{first}, {Bar("News")}");
    host.Change(new JsonObject { ["language"] = other });
    await window.Session.Refresh();
    Check("language: a message already seen in the other language goes away", Bar("News") is null, Bar("News"));
    host.Status["notice"] = null;
    await Settle();

    Click("PasswordButton");
    await Settle();
    var under = Page;
    Tell("sous la question");
    await window.Session.Refresh();
    host.Change(new JsonObject { ["language"] = mine, ["web"] = new JsonObject { ["port"] = 2299 } });
    await window.Session.Refresh();
    Check("language: an open question keeps its page", Page == under && Asked is not null);
    Asked!.Close(false);
    await Settle();
    await window.Session.Refresh();
    Check("language: once the question is closed, the page follows", Page != under && Find<TextBox>("Port").Text == "2299", Find<TextBox>("Port").Text);
    Check("language: a message that came under the question is still to be read", Bar("News") == "sous la question", Bar("News"));
    host.Status["notice"] = null;
    host.Change(new JsonObject { ["web"] = new JsonObject { ["port"] = 2283 } });
    await window.Session.Refresh();
    Check("settings changed elsewhere: the page shows it", Find<TextBox>("Port").Text == "2283", Find<TextBox>("Port").Text);
    Find<TextBox>("Port").Text = "2291";
    host.Change(new JsonObject { ["backup"] = new JsonObject { ["keep"] = 14 } });
    await window.Session.Refresh();
    Check("settings changed elsewhere: what is being typed stays", Find<TextBox>("Port").Text == "2291" && Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);
    await Go(Section.Home);
    await Go(Section.Options);
    Check("page left: what was typed and given up goes away", Find<TextBox>("Port").Text == "2283" && !Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);
    Orders(host);
    Check("language: and back", Page.Title == Say("Réglages", "Settings") && Speech.Now.Tongue == (English ? Tongue.En : Tongue.Fr), Page.Title);
  }

  async Task Others(FakeHost host)
  {
    await Go(Section.Logs);
    await Save("6-logs");
    await Go(Section.Options);
    Click(All<Button>().First(button => button.Content as string == Say("Mesurer", "Measure")));
    await Settle(1500);
    var size = Find<Setting>("SizeRow").Note;
    Check("space used is measured", size?.Contains(Say("libres sur ce disque", "free on this drive")) == true, size);
    await Save("7-settings");
    Find<TextBox>("Port").Text = "70000";
    var refused = !Find<Button>("Keep").IsEnabled;
    Find<TextBox>("Port").Text = "2290";
    Click("Keep");
    await Settle();
    Check("port: impossible one refused, possible one saved", refused && Orders(host) is [var saved] && Same(saved, """{"cmd":"save","settings":{"web":{"port":2290}}}"""));

    host.Refusals["save"] = "refus";
    Find<TextBox>("Port").Text = "80";
    Click("Keep");
    await Settle();
    Check("port refused: the real one comes back", Bar("Problem") == "Refus." && Find<TextBox>("Port").Text == "2290" && !Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);
    host.Refusals.Clear();
    Find<TextBox>("Port").Text = " 02291";
    Click("Keep");
    await Settle();
    Orders(host);
    Check("port saved: it is shown as the host keeps it", Find<TextBox>("Port").Text == "2291" && !Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);

    Click("PasswordButton");
    await Settle();
    var dialog = Asked!;
    var fields = All<PasswordBox>(dialog).ToList();
    void Type(string first, string second) => (fields[0].Password, fields[1].Password) = (first, second);
    Type("court", "court");
    var early = dialog.Ready;
    Type("nouveau mot de passe", "nouveau mot de pass€");
    Check("forgotten password: neither too short nor badly copied", !early && !dialog.Ready && dialog.Problem is not null, dialog.Problem);
    Type("nouveau mot de passe", "nouveau mot de passe");
    await Save("7-settings-password");
    await dialog.Act();
    await Settle();
    Check("password changed, without signing anyone out", Orders(host) is [var changed] && Same(changed, """{"cmd":"password","password":"nouveau mot de passe","disconnect":false}"""));
    var told = Asked is { Yes: null, Content: TextBlock text } ? text.Text : null;
    Check("the sign-in address is given again", told?.Contains("camille@exemple.fr") == true, told);
    await Save("7-settings-password-changed");
    Asked?.Close(false);
    await Settle();

    // At the smallest size allowed, everything must stay readable.
    (window.Width, window.Height) = (window.MinWidth, window.MinHeight);
    foreach (var section in (Section[])[Section.Home, Section.Resources, Section.Sharing, Section.Backups, Section.Updates, Section.Notes, Section.Options])
    {
      await Go(section);
      await Save($"8-small-{section}", tall: false);
    }
    (window.Width, window.Height) = (1140, 800);
  }

  async Task Absent(FakeHost host)
  {
    host.Alive = false;
    await window.Session.Refresh();
    Check("host closed: the panel says so and offers to start it again", ((UIElement)window.FindName("Absent")).IsVisible);
    await Save("0-missing");
    host.Alive = true;
    await window.Session.Refresh();
    Check("host back: so is the page", ((UIElement)window.FindName("Scroll")).IsVisible);
  }

  // ----- Gestes -----

  PageBase Page => (PageBase)((Decorator)window.FindName("Host")).Child;

  /// Question asked on top of the window, if there is one.
  Dialog? Asked => ((Grid)window.FindName("Layers")).Children.OfType<Dialog>().LastOrDefault();

  async Task Show(Place place, IHost host)
  {
    window = new MainWindow(place, new Session(host), Convert.ToBase64String(key.ExportSubjectPublicKeyInfo()))
    {
      WindowStartupLocation = WindowStartupLocation.Manual,
      Left = -20000,
      Top = 0,
      ShowActivated = false,
      ShowInTaskbar = false,
    };
    window.Show();
    await Settle(1000);
  }

  async Task Go(Section section)
  {
    window.Go(section);
    await Settle();
  }

  /// <summary>Lets the answers, the layout and the animations go through.</summary>
  static Task Settle(int milliseconds = 450) => Task.Delay(milliseconds);

  T Find<T>(string name) where T : class =>
    Page.FindName(name) as T ?? throw new InvalidOperationException($"'{name}' not found in {Page.GetType().Name}");

  IEnumerable<T> All<T>(DependencyObject? from = null) => Inside(from ?? Page).OfType<T>();

  static IEnumerable<DependencyObject> Inside(DependencyObject parent) =>
    LogicalTreeHelper.GetChildren(parent).OfType<DependencyObject>().SelectMany(child => Inside(child).Prepend(child));

  void Click(string name) => Click(Find<ButtonBase>(name));

  static void Click(ButtonBase button)
  {
    if (!button.IsEnabled || !button.IsVisible) throw new InvalidOperationException($"button '{button.Content}' not available");
    button.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
  }

  string Text(string name) => Find<TextBlock>(name).Text;

  bool Seen(string name) => Find<UIElement>(name).IsVisible;

  /// <summary>Text of a message, if it is shown.</summary>
  string? Bar(string name) =>
    (Page.FindName(name) ?? window.FindName(name)) is InfoBar { Shown: true } bar ? bar.Text ?? bar.Title : null;

  /// <summary>Commands received since the last time.</summary>
  static List<string> Orders(FakeHost host)
  {
    var orders = host.Orders.ToList();
    host.Orders.Clear();
    return orders;
  }

  static bool Same(string order, string expected)
  {
    var same = JsonNode.DeepEquals(JsonNode.Parse(order), JsonNode.Parse(expected));
    if (!same) Console.WriteLine($"  received {order}\n  expected {expected}");
    return same;
  }

  // ----- Photographies -----

  /// <summary>
  /// Photographs the window in both themes; <paramref name="tall"/> makes it longer until it shows the whole page,
  /// except under a question, which the user sees in the middle of their window.
  /// </summary>
  async Task Save(string name, bool tall = true)
  {
    foreach (var (mode, tone) in Themes.Where(each => theme is null || each.Name == theme))
    {
      Application.Current.ThemeMode = mode;
      await Settle();
      ReadTexts();
      ReadTongue();
      ReadAloud();
      PointAt();
      MeasureEdges(name);
      if (Asked is null) MeasureGaps(name);
      var content = (FrameworkElement)window.Content;
      var scroll = (ScrollViewer)window.FindName("Scroll");
      var hidden = tall && Asked is null && scroll.IsVisible ? Math.Max(scroll.ExtentHeight - scroll.ViewportHeight, 0) : 0;
      var size = new Size(content.ActualWidth, Math.Ceiling(content.ActualHeight + hidden));
      // Without `UpdateLayout`: the window would interfere and put its content back to its own size.
      content.Measure(size);
      content.Arrange(new Rect(size));
      var bitmap = new RenderTargetBitmap((int)Math.Ceiling(size.Width), (int)size.Height, 96, 96, PixelFormats.Pbgra32);
      var back = new DrawingVisual();
      using (var drawing = back.RenderOpen()) drawing.DrawRectangle((Brush)window.FindResource("SolidBackgroundFillColorBaseBrush"), null, new Rect(size));
      bitmap.Render(back);
      bitmap.Render(content);
      var encoder = new PngBitmapEncoder { Frames = { BitmapFrame.Create(bitmap) } };
      using var file = File.Create(Path.Combine(folder, $"{name}-{tone}.png"));
      encoder.Save(file);
      // The window gives its content its real size back.
      var frame = (UIElement)VisualTreeHelper.GetParent(content);
      frame.InvalidateMeasure();
      frame.InvalidateArrange();
      window.UpdateLayout();
    }
  }

  /// <summary>
  /// Notes what does not have the size of its frame without having asked for it: WPF sometimes leaves a text at 12 points,
  /// without saying so.
  /// </summary>
  void ReadTexts()
  {
    static double Points(DependencyObject element) => (double)element.GetValue(TextBlock.FontSizeProperty);
    // The pieces of a text are not visual elements.
    var elements = Visuals(window).SelectMany(each => each is TextBlock ? Inside(each).Prepend(each) : [each]);
    foreach (var each in elements.Where(each => each is FrameworkElement or FrameworkContentElement))
    {
      if (DependencyPropertyHelper.GetValueSource(each, TextBlock.FontSizeProperty).BaseValueSource > BaseValueSource.Inherited) continue;
      var frame = LogicalTreeHelper.GetParent(each) ?? VisualTreeHelper.GetParent(each);
      if (Points(each) == Points(frame)) continue;
      var words = each switch
      {
        TextBlock text => text.Text,
        System.Windows.Documents.Run run => run.Text,
        ContentControl { Content: string text } => text,
        _ => "",
      };
      misfits.Add($"{each.GetType().Name} '{words}': {Points(each)} instead of {Points(frame)}");
    }
  }

  /// <summary>Notes the texts written in the other language, tooltips and names read aloud included.</summary>
  void ReadTongue()
  {
    var other = English ? FrenchWords : EnglishWords;
    foreach (var each in Visuals(window).OfType<FrameworkElement>().Where(each => each.IsVisible))
    {
      foreach (var words in (string?[])[(each as TextBlock)?.Text, each.ToolTip as string, System.Windows.Automation.AutomationProperties.GetName(each), (each as Setting)?.Note])
      {
        // Addresses, paths, commands, names of tools and logs are written the same way everywhere.
        if (string.IsNullOrEmpty(words) || words.Contains("://") || words.Contains(":\\") || words.Contains("[Immich") || words is "Français" or "English") continue;
        if (other.IsMatch(words.Replace("Windows Update", ""))) strangers.Add($"{Page.GetType().Name} : {words}");
      }
    }
  }

  /// <summary>Notes the buttons that do not say which row they belong to, and the figures cut off for lack of room.</summary>
  void ReadAloud()
  {
    foreach (var button in All<Setting>().SelectMany(line => All<Button>(line)).Concat(Page is HomePage ? All<Button>(Find<Addresses>("Addresses")) : []))
    {
      if (button.IsVisible && AutomationProperties.GetHelpText(button).Length == 0) mute.Add($"{Page.GetType().Name} : {button.Content} {button.ToolTip}");
    }
    // The rows of a list are read through the object they show: without a text of its own, it would give its internal form.
    foreach (var name in Peers(UIElementAutomationPeer.CreatePeerForElement(window)).Select(peer => peer.GetName()))
    {
      if (name.Contains("{ ") || name.Contains(nameof(WindowsEdition))) mute.Add($"{Page.GetType().Name} : {name}");
      heard++;
    }
    foreach (var text in Visuals(Page).OfType<TextBlock>().Where(each => each is { IsVisible: true, TemplatedParent: Tile } && each.TextTrimming != TextTrimming.None))
    {
      var needed = new FormattedText(text.Text, Culture, text.FlowDirection, new Typeface(text.FontFamily, text.FontStyle, text.FontWeight, text.FontStretch), text.FontSize, Brushes.Black, 1).Width;
      if (needed > text.ActualWidth + 1) cut.Add($"'{text.Text}': {needed:0} points, {text.ActualWidth:0} available");
    }
  }

  /// <summary>Asks everything that can be clicked which cursor it shows, as Windows does when the mouse passes over it.</summary>
  void PointAt()
  {
    foreach (var each in Visuals(window).OfType<Control>().Where(each => each is { IsVisible: true, IsEnabled: true } and (ButtonBase or ListBoxItem or ComboBox or Slider) and not RepeatButton))
    {
      // The deepest of its elements, since that is the one the mouse touches.
      var touched = Visuals(each).OfType<FrameworkElement>().LastOrDefault(inner => inner is { IsVisible: true, IsHitTestVisible: true }) ?? each;
      var question = new QueryCursorEventArgs(Mouse.PrimaryDevice, 0) { RoutedEvent = Mouse.QueryCursorEvent };
      touched.RaiseEvent(question);
      if (question.Cursor != Cursors.Hand) arrows.Add($"{Page.GetType().Name}: {each.GetType().Name} '{(each as ContentControl)?.Content}' shows {question.Cursor?.ToString() ?? "the arrow"}");
      pointed++;
    }
    foreach (var bar in Visuals(window).OfType<RepeatButton>().Where(bar => bar.IsVisible && Above(bar).Any(parent => parent is ScrollBar)))
    {
      if (bar.Cursor is not null) arrows.Add($"{Page.GetType().Name}: scroll bar, {bar.Cursor}");
    }
  }

  /// Elements whose cursor was asked for, and names read as by a screen reader.
  int pointed, heard;

  static IEnumerable<AutomationPeer> Peers(AutomationPeer parent)
  {
    // Otherwise, it would return the rows from before the last update of the page.
    parent.ResetChildrenCache();
    return (parent.GetChildren() ?? []).SelectMany(child => Peers(child).Prepend(child));
  }

  /// <summary>The main block is at the same distance from the top, the right and the bottom of the window.</summary>
  void MeasureEdges(string name)
  {
    var frame = (FrameworkElement)window.Content;
    var block = Visuals(frame).OfType<Border>().First(border => Grid.GetColumn(border) == 1);
    var (from, to) = (block.TranslatePoint(default, frame), block.TranslatePoint(new Point(block.ActualWidth, block.ActualHeight), frame));
    var (top, right, bottom) = (from.Y, frame.ActualWidth - to.X, frame.ActualHeight - to.Y);
    if (Math.Abs(top - right) > 0.6 || Math.Abs(top - bottom) > 0.6) edges.Add($"{name} : {top:0.#} at the top, {right:0.#} on the right, {bottom:0.#} at the bottom");
  }

  /// <summary>
  /// Measures the space between each frame and the one below: 4 points in a group, 12 between two frames, more
  /// only around a subtitle.
  /// </summary>
  void MeasureGaps(string name)
  {
    if (Page is LogsPage) return;
    var card = (Style)window.FindResource("Card");
    var frames = Visuals(Page).OfType<FrameworkElement>()
      .Where(each => each.IsVisible && (each is Setting or Tile or Graph or InfoBar || (each is Border border && border.Style == card && border.TemplatedParent is null)))
      .Where(each => !Above(each).Any(parent => parent is Setting or Tile or Graph or InfoBar))
      .Select(each => new Rect(each.TranslatePoint(default, Page), each.RenderSize)).ToList();
    foreach (var frame in frames)
    {
      var below = frames.Where(other => other.Top >= frame.Bottom - 1 && other.Left < frame.Right - 1 && other.Right > frame.Left + 1).Select(other => other.Top - frame.Bottom).DefaultIfEmpty(12).Min();
      if (Math.Abs(below - 4) > 0.6 && Math.Abs(below - 12) > 0.6 && below < 28) gaps.Add($"{name} : {below:0.#} points below a frame");
      var beside = frames.Where(other => other.Left >= frame.Right - 1 && Math.Abs(other.Top - frame.Top) < 1).Select(other => other.Left - frame.Right).DefaultIfEmpty(12).Min();
      if (Math.Abs(beside - 12) > 0.6) gaps.Add($"{name} : {beside:0.#} points between two neighboring frames");
    }
    var section = (Style)window.FindResource("Section");
    foreach (var title in Visuals(Page).OfType<TextBlock>().Where(each => each.IsVisible && each.Style == section))
    {
      var (top, bottom) = (title.TranslatePoint(default, Page).Y, title.TranslatePoint(new Point(0, title.ActualHeight), Page).Y);
      var over = frames.Where(frame => frame.Bottom <= top + 1).Select(frame => top - frame.Bottom).DefaultIfEmpty(28).Min();
      var under = frames.Where(frame => frame.Top >= bottom - 1).Select(frame => frame.Top - bottom).DefaultIfEmpty(12).Min();
      if (Math.Abs(over - 28) > 1.5 || Math.Abs(under - 12) > 1.5) gaps.Add($"{name}: '{title.Text}' has {over:0.#} points above and {under:0.#} below");
    }
    var (left, right) = (frames.Select(frame => frame.Left).DefaultIfEmpty(0).Min(), frames.Select(frame => frame.Right).DefaultIfEmpty(Page.ActualWidth).Max());
    if (Math.Abs(left) > 0.6 || Math.Abs(right - Page.ActualWidth) > 0.6) gaps.Add($"{name} : the frames go from {left:0.#} to {right:0.#} of {Page.ActualWidth:0.#}");
  }

  /// <summary>The two frames at the bottom of the home page have the same size.</summary>
  void CheckHome()
  {
    var sizes = Find<Tiles>("Live").Children.OfType<FrameworkElement>().Select(each => each.RenderSize).ToList();
    Check("home page: addresses and services, two equal frames", sizes is [var one, var two] && Math.Abs(one.Width - two.Width) < 0.6 && Math.Abs(one.Height - two.Height) < 0.6, string.Join(" and ", sizes));
  }

  static IEnumerable<DependencyObject> Above(DependencyObject element)
  {
    for (var parent = VisualTreeHelper.GetParent(element); parent is not null and not PageBase; parent = VisualTreeHelper.GetParent(parent)) yield return parent;
  }

  void CheckTexts()
  {
    static string? List(SortedSet<string> found) => found.Count == 0 ? null : $"{found.Count}\n  {string.Join("\n  ", found)}";
    Check("each text has the size of its frame", misfits.Count == 0, List(misfits));
    Check("no text in the other language", strangers.Count == 0, List(strangers));
    Check("even spacing on every page", gaps.Count == 0, List(gaps));
    Check("everything can be read aloud, and each button tells its row", mute.Count == 0 && heard > 0, List(mute) ?? $"{heard} names");
    Check("no figure cut off", cut.Count == 0, List(cut));
    Check("the hand on everything that can be clicked", arrows.Count == 0 && pointed > 0, List(arrows) ?? $"{pointed} times");
    Check("same margin at the top, right and bottom of the main block", edges.Count == 0, List(edges));
  }

  static IEnumerable<DependencyObject> Visuals(DependencyObject parent) =>
    Enumerable.Range(0, VisualTreeHelper.GetChildrenCount(parent))
      .Select(index => VisualTreeHelper.GetChild(parent, index))
      .SelectMany(child => Visuals(child).Prepend(child));
}
