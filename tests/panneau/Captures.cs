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
using static PanneauEssai.Program;
using static WindowsEdition.Panel.Speech;

namespace PanneauEssai;

/// <summary>Ouvre le vrai panneau hors de l'écran, s'en sert comme un utilisateur et photographie ce qu'il montre.</summary>
sealed class Captures(string folder, string? theme)
{
  static readonly (ThemeMode Mode, string Name)[] Themes = [(ThemeMode.Light, Say("clair", "light")), (ThemeMode.Dark, Say("sombre", "dark"))];

  /// Mots qui trahissent une langue. Chaque ensemble laisse de côté ce qui s'écrit pareil dans l'autre.
  static readonly Regex
    FrenchWords = new(@"[àâçéèêëîïôûùœ«»]|\b(le|la|les|des|du|une|et|est|dans|avec|pour|sur|vous|votre|ouvrir|depuis|aucune?)\b", RegexOptions.IgnoreCase),
    EnglishWords = new(@"\b(the|of|and|with|your|you|is|are|open|save|start|stop|none|from|this|computer|backup|settings|updates?)\b", RegexOptions.IgnoreCase);

  /// Textes qui n'ont pas la taille de leur cadre, toutes captures confondues.
  readonly SortedSet<string> misfits = [];

  /// Textes restés dans l'autre langue, et espaces qui ne suivent pas la règle.
  readonly SortedSet<string> strangers = [], gaps = [];

  /// Boutons d'une ligne qu'un lecteur d'écran lirait sans dire à quoi ils se rapportent, et chiffres coupés.
  readonly SortedSet<string> mute = [], cut = [];

  /// Ce qui se clique sans montrer la main, et marges inégales autour du bloc principal.
  readonly SortedSet<string> arrows = [], edges = [];

  /// Signe les mises à jour de l'essai, à la place de l'éditeur.
  readonly ECDsa key = ECDsa.Create(ECCurve.NamedCurves.nistP256);

  static readonly bool English = Speech.Now.Tongue == Tongue.En;

  MainWindow window = null!;

  // ----- Parcours -----

  /// <summary>Toutes les pages d'une vraie installation, sans rien y toucher.</summary>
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
    if (Directory.Exists(chosen)) throw new IOException($"{chosen} existe déjà");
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
    Check("accueil ouvert de lui-même", Page is HomePage && Text("State") == Say("Immich est en marche", "Immich is running"), Text("State"));
    await Save("1-accueil");
    CheckHome();

    var before = host.Status.DeepClone().AsObject();
    void Change(string changes)
    {
      foreach (var (name, value) in JsonNode.Parse(changes)!.AsObject().ToList()) host.Status[name] = value?.DeepClone();
    }
    Change($$"""{"phase":"starting","message":"{{Say("changement de version, sauvegarde de la base", "changing version, backing up the database")}}","setupNeeded":true,"addresses":[],"publicUrl":"","components":[]}""");
    await Settle(2200);
    Check("accueil suit l'état sans qu'on le demande", Text("State") == Say("Immich démarre", "Immich is starting") && Text("Detail").StartsWith(Say("Changement de version", "Changing version")), Text("Detail"));
    await Save("1-accueil-demarrage");
    Change($$$"""{"phase":"failed","message":"{{{Say("le port 2283 est déjà pris par un autre programme", "port 2283 is already used by another program")}}}","setupNeeded":false,"backup":{"running":false,"last":null,"error":"{{{Say("disque plein", "drive full")}}}"}}""");
    host.Status["notice"] = new JsonObject
    {
      ["date"] = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss"),
      ["good"] = false,
      ["text"] = Say("Le passage à la version 4.0.2.1 a échoué : délai dépassé. La version 4.0.1.3 est revenue avec vos données.", "Switching to version 4.0.2.1 failed: timed out. Version 4.0.1.3 is back with your data."),
    };
    await window.Session.Refresh();
    Check("accueil dit la panne et propose les journaux", Text("Detail").Contains("2283") && Seen("LogsButton") && Seen("StartButton") && !Seen("StopButton"));
    await Save("1-accueil-panne");
    host.Status["notice"] = null;
    Change("""{"phase":"stopped","message":"","backup":{"running":false,"last":null,"error":null}}""");
    await window.Session.Refresh();
    Check("arrêté : la version, et aucune phrase", Text("Detail") == $"Version {FakeHost.Installed}" && Seen("StartButton") && !Seen("OpenButton") && !Seen("Live"), Text("Detail"));
    await Save("1-accueil-arrete");
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    Change("""
      {
        "queues":{"active":2,"waiting":0,"failed":0}, "backup":{"running":false,"last":"2025-09-23 03:30:00","error":null}, "available":"4.0.2.1",
        "copy":{"running":true,"last":null,"files":12,"bytes":1288490188,"error":null}, "disks":[{"name":"C:","freeMb":4915,"totalMb":256000}]
      }
      """);
    await window.Session.Refresh();
    var (work, last) = (Find<Tile>("Work"), Find<Tile>("LastBackup"));
    Check("accueil : des tâches en cours ne sont pas « en attente »", work.Value == "2" && work.Note == Say("en cours", "in progress"), $"{work.Value} {work.Note}");
    Check("accueil : une vieille sauvegarde donne son année", last.Note == Say("2025, à 03:30", "2025, at 03:30"), $"{last.Value}, {last.Note}");
    var (room, copy) = (Find<Tile>("Room"), Find<Tile>("LastCopy"));
    Check("accueil : la place libre d'un seul disque", room.Value == Say("4,8 Go", "4.8 GB") && room.Note == Say("Disque C", "Drive C"), $"{room.Value} {room.Note}");
    Check("accueil : la copie en cours et ce qu'elle a ajouté", copy.Value == Say("En cours", "Running") && copy.Note == Say("1,2 Go", "1.2 GB"), $"{copy.Value} {copy.Note}");
    Check("accueil : une nouvelle version s'annonce", Bar("UpdateBar") == Say("Immich 4.0.2.1 est disponible.", "Immich 4.0.2.1 is available."), Bar("UpdateBar"));
    window.Width = 1100;
    await Save("1-accueil-vieille-sauvegarde");
    window.Width = 1140;
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    Change("""{"addresses":[],"publicUrl":""}""");
    await window.Session.Refresh();
    var closed = All<Button>(Find<Addresses>("Addresses")).Count(button => button.ToolTip as string == Say("Configurer", "Set up"));
    Check("chemins fermés : à configurer", closed == 2, closed);
    Check("accueil : le disque le plus rempli d'abord", room.Value == Say("21 Go", "21 GB") && room.Note == Say("Disque A, 64 Go sur C", "Drive A, 64 GB on C") && Bar("UpdateBar") is null, $"{room.Value} {room.Note}");
    await Save("1-accueil-seul");
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    var missing = Say("Les visages et la recherche par contenu demandent Microsoft Visual C++ (x64), qui manque ou ne se charge pas.", "Faces and smart search need Microsoft Visual C++ (x64), which is missing or does not load.");
    Change($$$"""{"mlProblem":"{{{missing}}}","mlRuntimeMissing":true,"queues":{"active":0,"waiting":0,"failed":0}}""");
    await window.Session.Refresh();
    await Settle();
    Check("accueil : Visual C++ absent, son téléchargement est proposé", Bar("RecognitionBar") == missing && Seen("RuntimeButton") && !Seen("ResourcesButton"), Bar("RecognitionBar"));
    await Save("1-accueil-sans-visual");
    Change("""{"mlProblem":"mémoire","mlRuntimeMissing":false}""");
    await window.Session.Refresh();
    Check("accueil : pour une autre cause, les ressources", !Seen("RuntimeButton") && Seen("ResourcesButton"));
    Change("""{"mlProblem":null}""");
    await window.Session.Refresh();
    await Save("1-accueil-calme");
    foreach (var (name, value) in before.ToList()) host.Status[name] = value?.DeepClone();
    await window.Session.Refresh();
  }

  async Task Resources(FakeHost host)
  {
    await Go(Section.Resources);
    await Save("2-ressources");
    var slider = All<Slider>(Find<Dial>("Cap")).Single();
    (slider.Value, slider.Value) = (30, 40);
    await Settle(700);
    Check("curseur : un seul enregistrement, une fois posé", Orders(host) is [var saved] && Same(saved, """{"cmd":"save","settings":{"limits":{"cpuPercent":40}}}"""));
    Find<Switch>("Window").IsChecked = true;
    await Settle();
    Check("plage horaire proposée la nuit", Orders(host) is [var night] && Same(night, """{"cmd":"save","settings":{"limits":{"window":["22:00","07:00"]}}}""") && Seen("Hours"));
    var refusal = Say("Les traitements ont besoin d'au moins 1024 Mo.", "Background work needs at least 1024 MB.");
    host.Refusals["save"] = refusal;
    Find<Switch>("Recognition").IsChecked = false;
    await Settle();
    Check("réglage refusé : la raison s'affiche, l'interrupteur revient", Find<Switch>("Recognition").On && Bar("Problem") == refusal, Bar("Problem"));
    host.Refusals.Clear();
    Click("HourButton");
    await Settle();
    Check("pause d'une heure", Orders(host) is [var pause] && Same(pause, """{"cmd":"pause","minutes":60}"""));
  }

  async Task Sharing(FakeHost host)
  {
    host.Status["lanBlocked"] = true;
    await window.Session.Refresh();
    await Go(Section.Sharing);
    await Save("3-partage-bloque");
    host.Status["lanBlocked"] = false;
    await window.Session.Refresh();
    await Save("3-partage");
    var sites = All<Button>().Select(button => button.Tag as string).Where(site => site is not null).ToList();
    Check("partage : liens en https seulement", sites.Count == 5 && sites.TrueForAll(site => site!.StartsWith("https://")), string.Join(" ", sites));
    Check("partage : la commande à copier porte le port", Find<CopyButton>("CopyTailscale").Text() == "tailscale serve --bg 2283", Find<CopyButton>("CopyTailscale").Text());
    Find<TextBox>("PublicUrl").Text = "https://nouvelle.exemple.fr ";
    Click("Keep");
    await Settle();
    Check("adresse publique enregistrée", Orders(host) is [var saved] && Same(saved, """{"cmd":"save","settings":{"web":{"publicUrl":"https://nouvelle.exemple.fr"}}}""") && !Find<Button>("Keep").IsEnabled);
  }

  async Task Backups(FakeHost host)
  {
    await Go(Section.Backups);
    Check("copie : sans dossier, rien à lancer", !Find<Button>("CopyButton").IsEnabled && !Find<Setting>("DailyCopyRow").IsEnabled && !Seen("TargetButton") && !Find<Switch>("DailyCopy").On);
    await Save("4-sauvegardes-sans-copie");
    ((BackupsPage)Page).SaveTarget(@"W:\Immich");
    await Settle();
    Check("copie : le premier dossier choisi la met en marche", Orders(host) is [var chosen] && Same(chosen, """{"cmd":"save","settings":{"copy":{"folder":"W:\\Immich","daily":true}}}""") && Find<Switch>("DailyCopy").On && Seen("TargetButton"));
    ((BackupsPage)Page).SaveTarget(@"W:\Photos");
    await Settle();
    Check("copie : un autre dossier ne change que l'endroit", Orders(host) is [var moved] && Same(moved, """{"cmd":"save","settings":{"copy":{"folder":"W:\\Photos"}}}""") && Find<Setting>("TargetRow").Note == @"W:\Photos");
    var done = Find<Setting>("CopyRow").Note;
    Check("copie : la dernière, et ce qu'elle a ajouté", done?.EndsWith(Say(", 124 fichiers, 3,2 Go", ", 124 files, 3.2 GB")) == true, done);
    await Save("4-sauvegardes");
    Click("CopyButton");
    host.Status["copy"] = JsonNode.Parse("""{"running":true,"last":null,"files":1,"bytes":52428800,"error":null}""");
    await window.Session.Refresh();
    Check("copie : lancée, puis en cours", Orders(host) is [var copy] && Same(copy, """{"cmd":"copy"}""") && Find<Setting>("CopyRow").Note == Say("En cours, 1 fichier, 50 Mo", "Running, 1 file, 50 MB") && !Seen("CopyButton"), Find<Setting>("CopyRow").Note);
    await Save("4-sauvegardes-copie");
    Click("StopButton");
    host.Status["copy"] = JsonNode.Parse($$"""{"running":false,"last":null,"files":0,"bytes":0,"error":"{{Say("W: est introuvable", "W: cannot be found")}}"}""");
    await window.Session.Refresh();
    Check("copie : arrêtée, et son échec se dit", Orders(host) is [var stop] && Same(stop, """{"cmd":"copy-stop"}""") && Bar("Missing") == Say("W: est introuvable.", "W: cannot be found.") && Seen("CopyButton"), Bar("Missing"));
    await Save("4-sauvegardes-copie-impossible");
    await Go(Section.Home);
    Check("copie : son échec se voit aussi à l'accueil", Bar("BackupBar")?.Contains(Say("incomplète", "incomplete")) == true, Bar("BackupBar"));
    host.Status["copy"]!["error"] = null;
    var last = host.Status["backup"]!["last"]!.DeepClone();
    host.Status["backup"]!["last"] = null;
    await window.Session.Save(new { backup = new { daily = false } });
    await window.Session.Refresh();
    var (backupNote, copyNote) = (Find<Tile>("LastBackup").Note, Find<Tile>("LastCopy").Note);
    Check("accueil : la copie quotidienne, même seule, dit son heure", backupNote == Say("Sauvegarde quotidienne désactivée", "Daily backup is off") && copyNote == Say("Chaque jour à 03:30", "Every day at 03:30"), $"{backupNote}, {copyNote}");
    await Go(Section.Backups);
    Check("copie quotidienne seule : son heure se choisit encore", Seen("Time") && !Seen("KeepRow") && Find<Setting>("DailyCopyRow").Note == Say("À 03:30", "At 03:30"), Find<Setting>("DailyCopyRow").Note);
    await Save("4-sauvegardes-copie-seule");
    host.Status["backup"]!["last"] = last;
    await window.Session.Save(new { backup = new { daily = true } });
    await window.Session.Refresh();
    await Settle();
    Orders(host);
    var items = Find<StackPanel>("Items").Children.OfType<Setting>().ToList();
    Check("sauvegardes listées", items.Count == 3 && items[2].Header as string == Say("Le 1er mai 2025 à 14:02", "May 1, 2025 at 14:02"), items[2].Header);

    // Son menu, une fois ouvert, en hérite : une police d'icônes n'y montrerait que des carrés.
    var font = All<MenuButton>(items[1]).Single().FontFamily.Source;
    Check("le menu d'une sauvegarde s'écrit en lettres", font.StartsWith("Segoe UI"), font);

    Click(All<Button>(items[1]).First());
    await Settle();
    var dialog = Asked!;
    await Save("4-sauvegardes-restaurer");
    var boxes = All<CheckBox>(dialog).ToList();
    Toggle(boxes[0]);
    Check("restaurer : rien de coché, rien à faire", !dialog.Ready);
    Toggle(boxes[1]);
    await dialog.Act();
    await Settle();
    Check("réglages seuls restaurés, puis retour à l'accueil", Page is HomePage && Orders(host) is [var restored] && Same(restored, """{"cmd":"restore","name":"b","database":false,"settings":true}"""));

    host.Status["blockedRestore"] = "b";
    await window.Session.Refresh();
    await Go(Section.Backups);
    await Save("4-sauvegardes-bloquee");
    Click(All<Button>(Find<InfoBar>("Refused")).First(button => button.Content as string == Say("Renoncer", "Cancel restore")));
    await Settle();
    Check("restauration bloquée : on peut renoncer", Orders(host) is [var given] && Same(given, """{"cmd":"restore-cancel"}"""));
    host.Status["blockedRestore"] = null;
  }

  async Task Updates(FakeHost host, string data)
  {
    // Une vraie source, signée : d'abord sans rien de neuf, puis avec une version à installer. Celle du projet est sur
    // Internet : l'essai choisit la sienne avant d'ouvrir la page.
    var source = Directory.CreateDirectory(Path.Combine(data, "source")).FullName;
    Publish(source, FakeHost.Installed, @"C:\Windows\System32\where.exe");
    if (Product.Feed.Length > 0) await window.Session.Save(new { update = new { feed = source } });
    Orders(host);
    await Go(Section.Updates);
    Check("mises à jour : l'ancien installateur est effacé", !Directory.Exists(Path.Combine(data, "tmp", "installateur")));
    if (Product.Feed.Length == 0) Check("mises à jour : construit sans adresse, le panneau ne cherche rien", Text("State") == $"Immich {FakeHost.Installed}" && !Seen("SearchButton") && !Seen("Offer") && !Seen("DailyRow"), Text("State"));
    Find<Switch>("Daily").IsChecked = false;
    await Settle();
    Check("mises à jour : la recherche quotidienne se coupe", Orders(host) is [var off] && Same(off, """{"cmd":"save","settings":{"update":{"check":false}}}"""));

    await window.Session.Save(new { update = new { feed = source, check = true } });
    await Settle();
    Orders(host);
    Check("mises à jour : à jour", Text("State") == Say("Vous êtes à jour", "You're up to date") && Text("Detail").Contains(Format.Day(DateTime.Now)) && Seen("DailyRow") && !Seen("Offer"), $"{Text("State")}, {Text("Detail")}");
    await Save("5-mises-a-jour");
    Publish(source, "9.9.9.1", null);
    Click("SearchButton");
    await Settle();
    Check("mises à jour : une nouvelle version est proposée", Seen("Offer") && Find<Setting>("Found").Header is "Immich 9.9.9.1" && Seen("InstallButton"), Text("State"));
    await Save("5-mises-a-jour-disponible");
    Click("InstallButton");
    await Settle(60);
    var going = Seen("Transfer") && !Seen("InstallButton") && !Find<Button>("SearchButton").IsEnabled;
    Click("CancelButton");
    await Settle();
    var workshop = Path.Combine(data, "tmp", "installateur");
    var left = Received(workshop);
    Check("mises à jour : un téléchargement s'abandonne, rien ne reste", going && Seen("InstallButton") && !Seen("Transfer") && left == 0 && Bar("Problem") is null, $"{left} fichier(s), {Bar("Problem")}");
    Publish(source, "9.9.9.1", @"C:\Windows\System32\where.exe");
    Click("SearchButton");
    await Settle();
    Click("InstallButton");
    await Settle(1500);
    Check("mises à jour : l'installateur reçu est lancé", Bar("Problem") is null && Received(workshop) == 1, Bar("Problem"));
    File.Delete(Path.Combine(source, "latest.json"));
    Click("SearchButton");
    await Settle();
    Check("mises à jour : une recherche impossible se dit", Text("State") == Say("Recherche impossible", "Couldn't check for updates"), Text("Detail"));
    await Save("5-mises-a-jour-impossible");
    await Interrupt(host, source, workshop);

    // Enregistrée 4.0.1-2, elle s'écrit 4.0.1.2, et se demande sous le nom qu'elle a.
    var note = Find<Setting>("PreviousRow").Note;
    Click("BackButton");
    await Settle();
    Check("version précédente : son numéro s'écrit comme les autres", note == "Immich 4.0.1.2" && Asked!.Title!.Contains("Immich 4.0.1.2"), $"{note}, {Asked!.Title}");
    await Save("5-mises-a-jour-revenir");
    await Asked!.Act();
    await Settle();
    Check("retour à la version précédente, puis à l'accueil", Page is HomePage && Orders(host) is [var back] && Same(back, """{"cmd":"update","version":"4.0.1-2"}"""));
  }

  /// <summary>Une source muette, une page quittée, une langue changée : rien de tardif ne doit compter.</summary>
  async Task Interrupt(FakeHost host, string source, string workshop)
  {
    // Accepte les connexions, et ne répond jamais.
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
    Check("source changée pendant une recherche : l'ancienne réponse ne compte pas", waiting && Text("State") == Say("Vous êtes à jour", "You're up to date"), Text("State"));
    Orders(host);

    // Ce n'est pas un programme : le lancer se voit, puisque Windows le refuse.
    var text = Path.Combine(source, "texte");
    File.WriteAllText(text, "essai");
    Publish(source, "9.9.9.1", text);
    Click("SearchButton");
    await Settle();
    Click("InstallButton");
    window.Go(Section.Notes);
    await Settle(900);
    Check("page quittée pendant le téléchargement : rien ne se lance", Bar("Problem") is null && Received(workshop) == 1, Bar("Problem"));
    await Go(Section.Updates);
    var button = Find<Button>("InstallButton");
    Check("page retrouvée : l'installateur attend", button.IsVisible && button.Content as string == Say("Installer", "Install") && Received(workshop) == 1, button.Content);
    await Save("5-mises-a-jour-prete");
    Click(button);
    await Settle();
    Check("page retrouvée : il se lance d'un clic, sans être téléchargé de nouveau", Bar("Problem")?.StartsWith(Say("L'installateur ne se lance pas", "The installer does not start")) == true && Received(workshop) == 1, Bar("Problem"));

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
    Check("langue changée pendant un téléchargement : on peut recommencer", going && again && Bar("Problem") is null && Received(workshop) == 0, Bar("Problem"));
    await window.Session.Save(new { language = English ? "en" : "fr" });
    await Settle();

    Click("InstallButton");
    await Settle(60);
    going = Seen("Transfer");
    var other = Directory.CreateDirectory(Path.Combine(source, "ailleurs")).FullName;
    Publish(other, FakeHost.Installed, @"C:\Windows\System32\where.exe");
    await Follow(other);
    await Settle(900);
    var idle = Find<Button>("SearchButton").IsEnabled && Find<Setting>("PreviousRow").IsEnabled && !Seen("Offer");
    Check("source changée pendant un téléchargement : il s'arrête, la page repart à neuf", going && idle && Received(workshop) == 0 && Bar("Problem") is null, $"{Received(workshop)} fichier(s), {Bar("Problem")}");

    var (program, trace) = (Path.Combine(source, "lent.exe"), Path.Combine(source, "lancements"));
    await Build(program, trace);
    Publish(source, "9.9.9.3", program);
    await Follow(source);
    await Settle();
    Click("InstallButton");
    // L'état est relu en plein téléchargement.
    await window.Session.Refresh();
    // Regardé sans arrêt : la relecture suivante de l'état corrigerait le bouton.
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
    Check("langue changée pendant l'installation : pas de second installateur", !idling && blocked && launches == 1 && second.IsEnabled, $"{launches} lancement(s)");
    await window.Session.Save(new { language = English ? "en" : "fr" });
    await Follow("");
    await Settle();
    Orders(host);
  }

  /// <summary>
  /// Fabrique un programme qui note chaque lancement dans <paramref name="trace"/>, puis dure deux secondes. Le compilateur
  /// est celui que tout Windows contient.
  /// </summary>
  static async Task Build(string program, string trace)
  {
    var code = Path.ChangeExtension(program, ".cs");
    File.WriteAllText(code, $"class P {{ static void Main() {{ System.IO.File.AppendAllText(@\"{trace}\", \"1\"); System.Threading.Thread.Sleep(2000); }} }}");
    var compiler = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.Windows), @"Microsoft.NET\Framework64\v4.0.30319\csc.exe");
    using var process = Process.Start(new ProcessStartInfo(compiler, ["/nologo", "/target:winexe", $"/out:{program}", code]) { UseShellExecute = false, CreateNoWindow = true })!;
    await process.WaitForExitAsync();
    if (process.ExitCode != 0) throw new InvalidOperationException("programme d'essai non compilé");
  }

  static int Received(string workshop) => Directory.Exists(workshop) ? Directory.GetFiles(workshop, "*", SearchOption.AllDirectories).Length : 0;

  /// <summary>Pose dans <paramref name="folder"/> une version signée par cet essai ; sans programme, un très gros fichier.</summary>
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
    // Ces listes sont faites de modèles : elles n'existent que dans l'arbre visuel.
    List<string> Read() => [.. Visuals(Page).OfType<TextBlock>().Where(text => text.IsVisible).Select(text => text.Text)];
    // Dans l'ordre des versions : ce que chacune montre de ses notes.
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
    Check("notes de version : la dernière en grand, les autres repliées",
      Lines() == latest.Changes.Length && read.Contains($"Version {latest.Version}") && read.Contains(Say("Installée", "Installed")) && past.TrueForAll(notes => read.Contains(notes.Version)), $"{Lines()} notes");
    await Save("9-notes");

    var fold = Folds()[0];
    Check("notes de version : chaque version repliée se lit à voix haute", Folds().Select(AutomationProperties.GetName).SequenceEqual(past.Select(notes => $"Version {notes.Version}")), string.Join(", ", Folds().Select(AutomationProperties.GetName)));
    Toggle(fold);
    await Settle();
    Check("notes de version : une version se déplie", Lines() == latest.Changes.Length + past[0].Changes.Length, Lines());
    await Save("9-notes-depliee");
    await Go(Section.Home);
    await Go(Section.Notes);
    Check("notes de version : elle l'est encore au retour", Folds()[0].IsChecked == true && Lines() == latest.Changes.Length + past[0].Changes.Length, Lines());
    Toggle(Folds()[0]);
    await Settle();
    Check("notes de version : et se replie", Lines() == latest.Changes.Length, Lines());

    // Sans accent ni majuscule.
    Find<TextBox>("Query").Text = Say("SIGNEES", "SIGNED BY");
    await Settle();
    Check("notes de version : recherche, le résultat déplié", Lines() == 1 && Folds() is [{ IsChecked: true }] && Read().Contains("4.0.1.1") && !Seen("Latest"), Lines());
    await Save("9-notes-recherche");
    Find<TextBox>("Query").Text = "4.0.1.2";
    await Settle();
    Check("notes de version : un numéro donne toute la version", Lines() == Releases.All.Single(notes => notes.Version == "4.0.1.2").Changes.Length, Lines());
    Find<TextBox>("Query").Text = "zzz";
    await Settle();
    Check("notes de version : rien trouvé, et c'est dit", Lines() == 0 && Seen("Empty") && !Seen("Before") && !Seen("Latest"));
    Find<TextBox>("Query").Text = "";
    ((ISelectionItemProvider)UIElementAutomationPeer.CreatePeerForElement(Choose(Say("Corrections", "Fixes"))).GetPattern(PatternInterface.SelectionItem)).Select();
    await Settle();
    Check("notes de version : une seule sorte, partout", Lines() == Releases.All.Sum(notes => notes.Changes.Count(change => change.Sort == Sort.Fixed)) && !Seen("Empty"), Lines());
    await Save("9-notes-corrections");
    Choose(Say("Tout", "All")).IsChecked = true;
    await Settle();
    Check("notes de version : tout revient, replié", Lines() == latest.Changes.Length && Folds().TrueForAll(each => each.IsChecked == false), Lines());
  }

  /// <summary>Bascule comme le ferait un lecteur d'écran : aucun clic n'est envoyé.</summary>
  static void Toggle(ToggleButton button) =>
    ((IToggleProvider)UIElementAutomationPeer.CreatePeerForElement(button).GetPattern(PatternInterface.Toggle)).Toggle();

  /// <summary>Change la langue depuis les réglages, puis revient à celle de l'essai.</summary>
  async Task Language(FakeHost host)
  {
    await Go(Section.Options);
    Check("à propos : la version installée et celle d'Immich", Text("Versions") == $"{Product.Name} {FakeHost.Installed}, {Say("avec", "with")} Immich {Releases.All[0].Immich}", Text("Versions"));
    var (mine, other) = English ? ("en", "fr") : ("fr", "en");
    Find<Choice>("Spoken").SelectedIndex = English ? 0 : 1;
    await Settle();
    var menu = ((ListBox)window.FindName("Navigation")).Items.OfType<ListBoxItem>().Select(item => item.Content as string).ToList();
    var turned = Page is OptionsPage && Page.Title == (English ? "Réglages" : "Settings") && menu[0] == (English ? "Accueil" : "Home") && menu[^1] == Page.Title;
    Check("langue : la fenêtre entière bascule sans se rouvrir", turned && Orders(host) is [var saved] && Same(saved, $$$"""{"cmd":"save","settings":{"language":"{{{other}}}"}}"""), string.Join(", ", menu));
    var switches = All<Switch>().Select(each => each.Word).Distinct().ToList();
    Check("langue : les interrupteurs aussi", switches.TrueForAll(word => English ? word is "Activé" or "Désactivé" : word is "On" or "Off"), string.Join(", ", switches));

    // Un événement qui arrive avec le changement de langue n'a pas encore été lu.
    void Tell(string words) => host.Status["notice"] = new JsonObject { ["date"] = DateTime.Now.ToString("yyyy-MM-dd HH:mm:ss"), ["good"] = true, ["text"] = words };
    Tell("premier");
    await window.Session.Refresh();
    var first = Bar("News");
    Tell("second");
    host.Change(new JsonObject { ["language"] = mine });
    await window.Session.Refresh();
    Check("langue : un message arrivé en même temps s'affiche", first == "premier" && Bar("News") == "second", $"{first}, {Bar("News")}");
    host.Change(new JsonObject { ["language"] = other });
    await window.Session.Refresh();
    Check("langue : un message déjà vu dans l'autre langue s'efface", Bar("News") is null, Bar("News"));
    host.Status["notice"] = null;
    await Settle();

    Click("PasswordButton");
    await Settle();
    var under = Page;
    Tell("sous la question");
    await window.Session.Refresh();
    host.Change(new JsonObject { ["language"] = mine, ["web"] = new JsonObject { ["port"] = 2299 } });
    await window.Session.Refresh();
    Check("langue : une question ouverte garde sa page", Page == under && Asked is not null);
    Asked!.Close(false);
    await Settle();
    await window.Session.Refresh();
    Check("langue : la question fermée, la page suit", Page != under && Find<TextBox>("Port").Text == "2299", Find<TextBox>("Port").Text);
    Check("langue : un message arrivé sous la question reste à lire", Bar("News") == "sous la question", Bar("News"));
    host.Status["notice"] = null;
    host.Change(new JsonObject { ["web"] = new JsonObject { ["port"] = 2283 } });
    await window.Session.Refresh();
    Check("réglages changés ailleurs : la page le montre", Find<TextBox>("Port").Text == "2283", Find<TextBox>("Port").Text);
    Find<TextBox>("Port").Text = "2291";
    host.Change(new JsonObject { ["backup"] = new JsonObject { ["keep"] = 14 } });
    await window.Session.Refresh();
    Check("réglages changés ailleurs : une saisie en cours reste", Find<TextBox>("Port").Text == "2291" && Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);
    await Go(Section.Home);
    await Go(Section.Options);
    Check("page quittée : la saisie abandonnée s'efface", Find<TextBox>("Port").Text == "2283" && !Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);
    Orders(host);
    Check("langue : et revient", Page.Title == Say("Réglages", "Settings") && Speech.Now.Tongue == (English ? Tongue.En : Tongue.Fr), Page.Title);
  }

  async Task Others(FakeHost host)
  {
    await Go(Section.Logs);
    await Save("6-journaux");
    await Go(Section.Options);
    Click(All<Button>().First(button => button.Content as string == Say("Mesurer", "Measure")));
    await Settle(1500);
    var size = Find<Setting>("SizeRow").Note;
    Check("place occupée mesurée", size?.Contains(Say("libres sur ce disque", "free on this drive")) == true, size);
    await Save("7-reglages");
    Find<TextBox>("Port").Text = "70000";
    var refused = !Find<Button>("Keep").IsEnabled;
    Find<TextBox>("Port").Text = "2290";
    Click("Keep");
    await Settle();
    Check("port : impossible refusé, possible enregistré", refused && Orders(host) is [var saved] && Same(saved, """{"cmd":"save","settings":{"web":{"port":2290}}}"""));

    host.Refusals["save"] = "refus";
    Find<TextBox>("Port").Text = "80";
    Click("Keep");
    await Settle();
    Check("port refusé : le vrai revient", Bar("Problem") == "Refus." && Find<TextBox>("Port").Text == "2290" && !Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);
    host.Refusals.Clear();
    Find<TextBox>("Port").Text = " 02291";
    Click("Keep");
    await Settle();
    Orders(host);
    Check("port enregistré : il s'affiche tel que l'hôte le garde", Find<TextBox>("Port").Text == "2291" && !Find<Button>("Keep").IsEnabled, Find<TextBox>("Port").Text);

    Click("PasswordButton");
    await Settle();
    var dialog = Asked!;
    var fields = All<PasswordBox>(dialog).ToList();
    void Type(string first, string second) => (fields[0].Password, fields[1].Password) = (first, second);
    Type("court", "court");
    var early = dialog.Ready;
    Type("nouveau mot de passe", "nouveau mot de pass€");
    Check("mot de passe oublié : ni trop court, ni mal recopié", !early && !dialog.Ready && dialog.Problem is not null, dialog.Problem);
    Type("nouveau mot de passe", "nouveau mot de passe");
    await Save("7-reglages-mot-de-passe");
    await dialog.Act();
    await Settle();
    Check("mot de passe changé, sans déconnecter personne", Orders(host) is [var changed] && Same(changed, """{"cmd":"password","password":"nouveau mot de passe","disconnect":false}"""));
    var told = Asked is { Yes: null, Content: TextBlock text } ? text.Text : null;
    Check("l'adresse de connexion est rappelée", told?.Contains("camille@exemple.fr") == true, told);
    await Save("7-reglages-mot-de-passe-change");
    Asked?.Close(false);
    await Settle();

    // À la plus petite taille permise, tout doit rester lisible.
    (window.Width, window.Height) = (window.MinWidth, window.MinHeight);
    foreach (var section in (Section[])[Section.Home, Section.Resources, Section.Sharing, Section.Backups, Section.Updates, Section.Notes, Section.Options])
    {
      await Go(section);
      await Save($"8-petit-{section}", tall: false);
    }
    (window.Width, window.Height) = (1140, 800);
  }

  async Task Absent(FakeHost host)
  {
    host.Alive = false;
    await window.Session.Refresh();
    Check("hôte fermé : le panneau le dit et propose de le relancer", ((UIElement)window.FindName("Absent")).IsVisible);
    await Save("0-absent");
    host.Alive = true;
    await window.Session.Refresh();
    Check("hôte revenu : la page aussi", ((UIElement)window.FindName("Scroll")).IsVisible);
  }

  // ----- Gestes -----

  PageBase Page => (PageBase)((Decorator)window.FindName("Host")).Child;

  /// Question posée par-dessus la fenêtre, s'il y en a une.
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

  /// <summary>Laisse passer les réponses, la mise en page et les animations.</summary>
  static Task Settle(int milliseconds = 450) => Task.Delay(milliseconds);

  T Find<T>(string name) where T : class =>
    Page.FindName(name) as T ?? throw new InvalidOperationException($"« {name} » introuvable dans {Page.GetType().Name}");

  IEnumerable<T> All<T>(DependencyObject? from = null) => Inside(from ?? Page).OfType<T>();

  static IEnumerable<DependencyObject> Inside(DependencyObject parent) =>
    LogicalTreeHelper.GetChildren(parent).OfType<DependencyObject>().SelectMany(child => Inside(child).Prepend(child));

  void Click(string name) => Click(Find<ButtonBase>(name));

  static void Click(ButtonBase button)
  {
    if (!button.IsEnabled || !button.IsVisible) throw new InvalidOperationException($"bouton « {button.Content} » indisponible");
    button.RaiseEvent(new RoutedEventArgs(ButtonBase.ClickEvent));
  }

  string Text(string name) => Find<TextBlock>(name).Text;

  bool Seen(string name) => Find<UIElement>(name).IsVisible;

  /// <summary>Texte d'un message, s'il est affiché.</summary>
  string? Bar(string name) =>
    (Page.FindName(name) ?? window.FindName(name)) is InfoBar { Shown: true } bar ? bar.Text ?? bar.Title : null;

  /// <summary>Ordres reçus depuis la dernière fois.</summary>
  static List<string> Orders(FakeHost host)
  {
    var orders = host.Orders.ToList();
    host.Orders.Clear();
    return orders;
  }

  static bool Same(string order, string expected)
  {
    var same = JsonNode.DeepEquals(JsonNode.Parse(order), JsonNode.Parse(expected));
    if (!same) Console.WriteLine($"  reçu    {order}\n  attendu {expected}");
    return same;
  }

  // ----- Photographies -----

  /// <summary>
  /// Photographie la fenêtre dans les deux thèmes ; <paramref name="tall"/> l'allonge jusqu'à montrer toute la page,
  /// sauf sous une question, que l'utilisateur voit au milieu de sa fenêtre.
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
      // Sans `UpdateLayout` : la fenêtre s'en mêlerait et remettrait son contenu à sa taille.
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
      // La fenêtre redonne sa vraie taille à son contenu.
      var frame = (UIElement)VisualTreeHelper.GetParent(content);
      frame.InvalidateMeasure();
      frame.InvalidateArrange();
      window.UpdateLayout();
    }
  }

  /// <summary>
  /// Retient ce qui n'a pas la taille de son cadre sans l'avoir demandé : WPF laisse parfois un texte à 12 points, sans
  /// rien dire.
  /// </summary>
  void ReadTexts()
  {
    static double Points(DependencyObject element) => (double)element.GetValue(TextBlock.FontSizeProperty);
    // Les morceaux d'un texte ne sont pas des éléments visuels.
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
      misfits.Add($"{each.GetType().Name} « {words} » : {Points(each)} au lieu de {Points(frame)}");
    }
  }

  /// <summary>Retient les textes écrits dans l'autre langue, infobulles et noms lus à voix haute compris.</summary>
  void ReadTongue()
  {
    var other = English ? FrenchWords : EnglishWords;
    foreach (var each in Visuals(window).OfType<FrameworkElement>().Where(each => each.IsVisible))
    {
      foreach (var words in (string?[])[(each as TextBlock)?.Text, each.ToolTip as string, System.Windows.Automation.AutomationProperties.GetName(each), (each as Setting)?.Note])
      {
        // Adresses, chemins, commandes, noms d'outils et journaux s'écrivent pareil partout.
        if (string.IsNullOrEmpty(words) || words.Contains("://") || words.Contains(":\\") || words.Contains("[Immich") || words is "Français" or "English") continue;
        if (other.IsMatch(words.Replace("Windows Update", ""))) strangers.Add($"{Page.GetType().Name} : {words}");
      }
    }
  }

  /// <summary>Retient les boutons qui ne disent pas de quelle ligne ils sont, et les chiffres coupés faute de place.</summary>
  void ReadAloud()
  {
    foreach (var button in All<Setting>().SelectMany(line => All<Button>(line)).Concat(Page is HomePage ? All<Button>(Find<Addresses>("Addresses")) : []))
    {
      if (button.IsVisible && AutomationProperties.GetHelpText(button).Length == 0) mute.Add($"{Page.GetType().Name} : {button.Content} {button.ToolTip}");
    }
    // Les lignes d'une liste se lisent par l'objet qu'elles montrent : sans texte à lui, il donnerait son écriture interne.
    foreach (var name in Peers(UIElementAutomationPeer.CreatePeerForElement(window)).Select(peer => peer.GetName()))
    {
      if (name.Contains("{ ") || name.Contains(nameof(WindowsEdition))) mute.Add($"{Page.GetType().Name} : {name}");
      heard++;
    }
    foreach (var text in Visuals(Page).OfType<TextBlock>().Where(each => each is { IsVisible: true, TemplatedParent: Tile } && each.TextTrimming != TextTrimming.None))
    {
      var needed = new FormattedText(text.Text, Culture, text.FlowDirection, new Typeface(text.FontFamily, text.FontStyle, text.FontWeight, text.FontStretch), text.FontSize, Brushes.Black, 1).Width;
      if (needed > text.ActualWidth + 1) cut.Add($"« {text.Text} » : {needed:0} points, {text.ActualWidth:0} de libres");
    }
  }

  /// <summary>Demande à tout ce qui se clique quel curseur il montre, comme Windows quand la souris passe dessus.</summary>
  void PointAt()
  {
    foreach (var each in Visuals(window).OfType<Control>().Where(each => each is { IsVisible: true, IsEnabled: true } and (ButtonBase or ListBoxItem or ComboBox or Slider) and not RepeatButton))
    {
      // Le plus profond de ses éléments, puisque c'est lui que la souris touche.
      var touched = Visuals(each).OfType<FrameworkElement>().LastOrDefault(inner => inner is { IsVisible: true, IsHitTestVisible: true }) ?? each;
      var question = new QueryCursorEventArgs(Mouse.PrimaryDevice, 0) { RoutedEvent = Mouse.QueryCursorEvent };
      touched.RaiseEvent(question);
      if (question.Cursor != Cursors.Hand) arrows.Add($"{Page.GetType().Name} : {each.GetType().Name} « {(each as ContentControl)?.Content} » montre {question.Cursor?.ToString() ?? "la flèche"}");
      pointed++;
    }
    foreach (var bar in Visuals(window).OfType<RepeatButton>().Where(bar => bar.IsVisible && Above(bar).Any(parent => parent is ScrollBar)))
    {
      if (bar.Cursor is not null) arrows.Add($"{Page.GetType().Name} : barre de défilement, {bar.Cursor}");
    }
  }

  /// Éléments dont le curseur a été demandé, et noms lus comme par un lecteur d'écran.
  int pointed, heard;

  static IEnumerable<AutomationPeer> Peers(AutomationPeer parent)
  {
    // Sinon, il rendrait les lignes d'avant la dernière mise à jour de la page.
    parent.ResetChildrenCache();
    return (parent.GetChildren() ?? []).SelectMany(child => Peers(child).Prepend(child));
  }

  /// <summary>Le bloc principal est à la même distance du haut, de la droite et du bas de la fenêtre.</summary>
  void MeasureEdges(string name)
  {
    var frame = (FrameworkElement)window.Content;
    var block = Visuals(frame).OfType<Border>().First(border => Grid.GetColumn(border) == 1);
    var (from, to) = (block.TranslatePoint(default, frame), block.TranslatePoint(new Point(block.ActualWidth, block.ActualHeight), frame));
    var (top, right, bottom) = (from.Y, frame.ActualWidth - to.X, frame.ActualHeight - to.Y);
    if (Math.Abs(top - right) > 0.6 || Math.Abs(top - bottom) > 0.6) edges.Add($"{name} : {top:0.#} en haut, {right:0.#} à droite, {bottom:0.#} en bas");
  }

  /// <summary>
  /// Mesure l'espace entre chaque cadre et celui du dessous : 4 points dans un groupe, 12 entre deux cadres, davantage
  /// seulement autour d'un intertitre.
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
      if (Math.Abs(below - 4) > 0.6 && Math.Abs(below - 12) > 0.6 && below < 28) gaps.Add($"{name} : {below:0.#} points sous un cadre");
      var beside = frames.Where(other => other.Left >= frame.Right - 1 && Math.Abs(other.Top - frame.Top) < 1).Select(other => other.Left - frame.Right).DefaultIfEmpty(12).Min();
      if (Math.Abs(beside - 12) > 0.6) gaps.Add($"{name} : {beside:0.#} points entre deux cadres voisins");
    }
    var section = (Style)window.FindResource("Section");
    foreach (var title in Visuals(Page).OfType<TextBlock>().Where(each => each.IsVisible && each.Style == section))
    {
      var (top, bottom) = (title.TranslatePoint(default, Page).Y, title.TranslatePoint(new Point(0, title.ActualHeight), Page).Y);
      var over = frames.Where(frame => frame.Bottom <= top + 1).Select(frame => top - frame.Bottom).DefaultIfEmpty(28).Min();
      var under = frames.Where(frame => frame.Top >= bottom - 1).Select(frame => frame.Top - bottom).DefaultIfEmpty(12).Min();
      if (Math.Abs(over - 28) > 1.5 || Math.Abs(under - 12) > 1.5) gaps.Add($"{name} : « {title.Text} » a {over:0.#} points au-dessus et {under:0.#} au-dessous");
    }
    var (left, right) = (frames.Select(frame => frame.Left).DefaultIfEmpty(0).Min(), frames.Select(frame => frame.Right).DefaultIfEmpty(Page.ActualWidth).Max());
    if (Math.Abs(left) > 0.6 || Math.Abs(right - Page.ActualWidth) > 0.6) gaps.Add($"{name} : les cadres vont de {left:0.#} à {right:0.#} sur {Page.ActualWidth:0.#}");
  }

  /// <summary>Les deux cadres du bas de l'accueil ont la même taille.</summary>
  void CheckHome()
  {
    var sizes = Find<Tiles>("Live").Children.OfType<FrameworkElement>().Select(each => each.RenderSize).ToList();
    Check("accueil : adresses et services, deux cadres égaux", sizes is [var one, var two] && Math.Abs(one.Width - two.Width) < 0.6 && Math.Abs(one.Height - two.Height) < 0.6, string.Join(" et ", sizes));
  }

  static IEnumerable<DependencyObject> Above(DependencyObject element)
  {
    for (var parent = VisualTreeHelper.GetParent(element); parent is not null and not PageBase; parent = VisualTreeHelper.GetParent(parent)) yield return parent;
  }

  void CheckTexts()
  {
    static string? List(SortedSet<string> found) => found.Count == 0 ? null : $"{found.Count}\n  {string.Join("\n  ", found)}";
    Check("chaque texte a la taille de son cadre", misfits.Count == 0, List(misfits));
    Check("aucun texte dans l'autre langue", strangers.Count == 0, List(strangers));
    Check("espaces uniformes dans toutes les pages", gaps.Count == 0, List(gaps));
    Check("tout se lit à voix haute, et chaque bouton dit sa ligne", mute.Count == 0 && heard > 0, List(mute) ?? $"{heard} noms");
    Check("aucun chiffre coupé", cut.Count == 0, List(cut));
    Check("la main sur tout ce qui se clique", arrows.Count == 0 && pointed > 0, List(arrows) ?? $"{pointed} fois");
    Check("même marge en haut, à droite et en bas du bloc principal", edges.Count == 0, List(edges));
  }

  static IEnumerable<DependencyObject> Visuals(DependencyObject parent) =>
    Enumerable.Range(0, VisualTreeHelper.GetChildrenCount(parent))
      .Select(index => VisualTreeHelper.GetChild(parent, index))
      .SelectMany(child => Visuals(child).Prepend(child));
}
