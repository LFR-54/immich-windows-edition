namespace WindowsEdition.Panel;

/// <summary>Sorte d'une note, dans l'ordre où elles se lisent.</summary>
public enum Sort
{
  New,
  Better,
  Fixed,
  Safe,
}

/// <summary>Une chose à dire d'une version.</summary>
/// <param name="Strong">Elle compte plus que les autres.</param>
public sealed record Change(Sort Sort, string Text, bool Strong = false)
{
  /// <summary>Ce qu'un lecteur d'écran dit de la ligne.</summary>
  public override string ToString() => Text;
}

/// <summary>Ce qu'une version apporte.</summary>
public sealed record Notes(string Version, DateTime Date, Change[] Changes)
{
  /// <summary>Version d'Immich sur laquelle elle repose : <c>4.0.1</c> pour <c>4.0.1.3</c>.</summary>
  public string Immich => Format.Immich(Version);
}

/// <summary>Notes de version, de la plus récente à la plus ancienne. La première est celle que l'on construit.</summary>
public static class Releases
{
  public static Notes[] All =>
  [
    new("4.0.1.6", new(2027, 1, 1),
    [
      new(Sort.New, Say("Copie quotidienne des photos et des sauvegardes vers un autre disque ou un cloud", "Daily copy of photos and backups to another drive or a cloud"), Strong: true),
      new(Sort.New, Say("Alerte Windows : disque presque plein, copie incomplète, nouvelle version", "Windows alert: drive almost full, incomplete copy, new version"), Strong: true),
      new(Sort.Better, Say("Accueil : espace libre et dernière copie", "Home: free space and last copy")),
      new(Sort.Better, Say("Mises à jour : plus d'adresse à saisir", "Updates: no address to enter any more")),
      new(Sort.Better, Say("Dossier des sauvegardes : un disque de ce PC, la copie s'occupe du cloud", "Backup folder: a drive of this PC, the copy takes care of the cloud")),
      new(Sort.Better, Say("Immich : FUTO Backups retiré, avec ses boutons « Not backed up » et « Set up Backups »", "Immich: FUTO Backups removed, with its “Not backed up” and “Set up Backups” buttons")),
      new(Sort.Safe, Say("Sauvegardes : celles à garder sont relues en entier avant d'effacer les anciennes", "Backups: the ones to keep are fully read before older ones are deleted")),
    ]),
    new("4.0.1.5", new(2026, 12, 31),
    [
      new(Sort.Fixed, Say("Immich ne démarrait pas si la fenêtre s'ouvrait pendant une mise à jour", "Immich did not start if the window opened during an update"), Strong: true),
      new(Sort.Fixed, Say("Installation possible par-dessus une version bloquée", "Can be installed over a version that is stuck")),
      new(Sort.Better, Say("Début d'une mise à jour inscrit dans les journaux", "Start of an update written to the logs")),
    ]),
    new("4.0.1.4", new(2026, 12, 31),
    [
      new(Sort.New, Say("L'application s'appelle Immich Windows Edition", "The application is now called Immich Windows Edition"), Strong: true),
      new(Sort.New, Say("Raccourcis, démarrage avec Windows et sauvegardes repris sous le nouveau nom", "Shortcuts, start with Windows and backups carried over to the new name")),
      new(Sort.Better, Say("Page Notes de version redessinée", "Release notes page redesigned"), Strong: true),
      new(Sort.Better, Say("Curseur en forme de main sur tout ce qui se clique", "Hand cursor over everything that can be clicked")),
      new(Sort.Fixed, Say("Même marge en haut, à droite et en bas du bloc principal", "Same margin at the top, right and bottom of the main block")),
      new(Sort.Fixed, Say("Démarrage avec Windows désactivé dans le Gestionnaire des tâches : respecté par les mises à jour", "Startup disabled in Task Manager: respected by updates")),
      new(Sort.Fixed, Say("Désinstallation : photothèque supprimée sur demande, même sans réglage modifié", "Uninstall: library deleted on request, even if no setting was changed")),
      new(Sort.Fixed, Say("Services et notes lus correctement par le Narrateur", "Services and notes read correctly by Narrator")),
    ]),
    new("4.0.1.3", new(2026, 12, 31),
    [
      new(Sort.New, Say("Interface et mode d'emploi en français ou en anglais, au choix dans les réglages", "Interface and user guide in French or English, chosen in the settings"), Strong: true),
      new(Sort.New, Say("Page Notes de version", "Release notes page"), Strong: true),
      new(Sort.New, Say("Partage : liens vers l'application mobile sur Google Play et l'App Store", "Sharing: links to the mobile app on Google Play and the App Store")),
      new(Sort.New, Say("Partage : commandes Tailscale, Cloudflare Tunnel et Caddy prêtes à copier", "Sharing: Tailscale, Cloudflare Tunnel and Caddy commands ready to copy")),
      new(Sort.Better, Say("Mises à jour : page refaite sur le modèle de Windows Update", "Updates: page redesigned after Windows Update"), Strong: true),
      new(Sort.Better, Say("Mises à jour : téléchargement suivi dans la page, annulable à tout moment", "Updates: download shown in the page, can be cancelled at any time")),
      new(Sort.Better, Say("Accueil : adresses et services côte à côte", "Home: addresses and services side by side")),
      new(Sort.Better, Say("Textes raccourcis dans tout le panneau", "Shorter texts throughout the panel")),
      new(Sort.Fixed, Say("Espacements inégaux dans Accueil et Partage", "Uneven spacing in Home and Sharing")),
      new(Sort.Fixed, Say("Restauration des réglages : en entier ou pas du tout", "Restoring settings: completely or not at all")),
    ]),
    new("4.0.1.2", new(2026, 12, 30),
    [
      new(Sort.New, Say("Logo officiel d'Immich : programme, barre des tâches, icône et installateur", "Official Immich logo: program, taskbar, icon and installer"), Strong: true),
      new(Sort.Better, Say("Panneau redessiné, plus arrondi, clair et sombre", "Redesigned, rounder panel, light and dark"), Strong: true),
      new(Sort.Better, Say("Icône près de l'horloge redessinée pour chaque état", "Icon near the clock redrawn for each state")),
    ]),
    new("4.0.1.1", new(2026, 12, 30),
    [
      new(Sort.New, Say("Immich 4.0.1 natif sous Windows 11, sans Docker ni WSL", "Immich 4.0.1 running natively on Windows 11, without Docker or WSL"), Strong: true),
      new(Sort.New, Say("Installateur, icône près de l'horloge et panneau de contrôle", "Installer, icon near the clock and control panel"), Strong: true),
      new(Sort.New, Say("Limites de processeur et de mémoire, pause automatique, plage horaire", "Processor and memory limits, automatic pause, working hours"), Strong: true),
      new(Sort.New, Say("Sauvegarde quotidienne, export chiffré, restauration", "Daily backup, encrypted export, restore")),
      new(Sort.New, Say("Mise à jour essayée à part, avec retour automatique en cas d'échec", "Updates tried separately, with automatic rollback on failure")),
      new(Sort.New, Say("IA locale, chargée seulement pendant qu'elle sert", "Local AI, loaded only while in use")),
      new(Sort.Better, Say("RaiDrive et lecteurs réseau : aperçu des RAW et début des vidéos lus au lieu des fichiers entiers", "RaiDrive and network drives: RAW previews and video headers read instead of whole files")),
      new(Sort.Better, Say("RaiDrive et lecteurs réseau : originaux jamais modifiés", "RaiDrive and network drives: originals never modified")),
      new(Sort.Better, Say("Vidéos : version lisible conservée si une conversion échoue", "Videos: playable version kept if a conversion fails")),
      new(Sort.Safe, Say("Mots de passe internes générés, base de données fermée au réseau", "Generated internal passwords, database closed to the network"), Strong: true),
      new(Sort.Safe, Say("Mises à jour signées par l'éditeur", "Updates signed by the publisher"), Strong: true),
    ]),
  ];
}
