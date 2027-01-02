namespace WindowsEdition.Panel;

/// <summary>Kind of a note, in the order in which they are read.</summary>
public enum Sort
{
  New,
  Better,
  Fixed,
  Safe,
}

/// <summary>One thing to say about a version.</summary>
/// <param name="Strong">It matters more than the others.</param>
public sealed record Change(Sort Sort, string Text, bool Strong = false)
{
  /// <summary>What a screen reader says of the line.</summary>
  public override string ToString() => Text;
}

/// <summary>What a version brings.</summary>
public sealed record Notes(string Version, DateTime Date, Change[] Changes);

/// <summary>Whose notes are read.</summary>
public enum Channel
{
  Edition,
  Immich,
}

/// <summary>Release notes, from the most recent to the oldest. The first one of each channel is the version being built.</summary>
public static class Releases
{
  public static Notes[] Of(Channel channel) => channel == Channel.Edition ? Edition : Immich;

  /// <summary>Page of the channel on GitHub, where every version is listed.</summary>
  public static string Site(Channel channel) =>
    channel == Channel.Edition ? "https://github.com/LFR-54/immich-windows-edition/releases" : "https://github.com/immich-app/immich/releases";

  /// <summary>Page of a version. Ours has none before <c>4.0.1.1</c>: those pages were not kept.</summary>
  public static string Site(Channel channel, string version) =>
    channel == Channel.Immich ? $"{Site(channel)}/tag/v{version}"
    : new Release(version, "", "", 0, "").IsNewerThan("4.0.1.6") ? $"{Site(channel)}/tag/{version}"
    : Site(channel);

  /// <summary>Ours. The first ones were numbered otherwise: the count started again at <c>4.0.1.1</c>.</summary>
  public static Notes[] Edition =>
  [
    new("4.0.1.1", new(2027, 1, 2),
    [
      new(Sort.New, Say("Photos et vidéos converties sur un lecteur distant, avec un cache réglable sur ce PC", "Photos and converted videos on a remote drive, with an adjustable cache on this computer"), Strong: true),
      new(Sort.New, Say("Accueil : étapes du démarrage et de l'arrêt, avec leur durée", "Home: steps of the start and of the stop, with the time they take"), Strong: true),
      new(Sort.New, Say("Installateur redessiné, en français ou en anglais", "Installer redesigned, in French or English"), Strong: true),
      new(Sort.New, Say("Réglages : réinitialisation d'Immich", "Settings: reset Immich")),
      new(Sort.New, Say("Notes de version d'Immich, à côté de celles de l'application", "Release notes of Immich, next to those of the application")),
      new(Sort.Better, Say("Dossiers, réglages et services sous le nom Immich Windows Edition, repris de l'ancienne installation", "Folders, settings and services named Immich Windows Edition, carried over from the old installation"), Strong: true),
      new(Sort.Better, Say("Sauvegarde quotidienne : attend la fin des traitements, deux heures au plus", "Daily backup: waits for the background work, for two hours at most")),
      new(Sort.Better, Say("Notes de version : longues listes repliées", "Release notes: long lists folded")),
      new(Sort.Fixed, Say("Restauration : photos qu'Immich a déplacées depuis la sauvegarde", "Restore: photos Immich has moved since the backup")),
    ]),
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
    new("4.0.1-5", new(2026, 12, 31),
    [
      new(Sort.Fixed, Say("Immich ne démarrait pas si la fenêtre s'ouvrait pendant une mise à jour", "Immich did not start if the window opened during an update"), Strong: true),
      new(Sort.Fixed, Say("Installation possible par-dessus une version bloquée", "Can be installed over a version that is stuck")),
      new(Sort.Better, Say("Début d'une mise à jour inscrit dans les journaux", "Start of an update written to the logs")),
    ]),
    new("4.0.1-4", new(2026, 12, 31),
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
    new("4.0.1-3", new(2026, 12, 31),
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
    new("4.0.1-2", new(2026, 12, 30),
    [
      new(Sort.New, Say("Logo officiel d'Immich : programme, barre des tâches, icône et installateur", "Official Immich logo: program, taskbar, icon and installer"), Strong: true),
      new(Sort.Better, Say("Panneau redessiné, plus arrondi, clair et sombre", "Redesigned, rounder panel, light and dark"), Strong: true),
      new(Sort.Better, Say("Icône près de l'horloge redessinée pour chaque état", "Icon near the clock redrawn for each state")),
    ]),
    new("4.0.1-1", new(2026, 12, 30),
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

  /// <summary>
  /// Those of Immich, shortened from <see href="https://github.com/immich-app/immich/releases"/>: what a user of this edition
  /// can see. Docker, translations and the rest are on the page of each version.
  /// </summary>
  public static Notes[] Immich =>
  [
    new("4.0.1", new(2026, 12, 21),
    [
      new(Sort.Fixed, Say("Bibliothèques externes : fichiers absents puis revenus, de nouveau visibles", "External libraries: files that were missing and came back show again"), Strong: true),
      new(Sort.Fixed, Say("Images JPEG de plus de 8192 × 8192 points enregistrées", "JPEG images larger than 8192 × 8192 saved")),
      new(Sort.Fixed, Say("Couleurs : profils, gamma et espaces de couleur", "Colors: profiles, gamma and color spaces")),
      new(Sort.Fixed, Say("IA : profils de couleur des photos pris en compte", "AI: color profiles of the photos taken into account")),
      new(Sort.Fixed, Say("Changement de version des plugins", "Upgrading plugins to a new version")),
      new(Sort.Fixed, Say("Android : délai choisi pour la sauvegarde", "Android: chosen delay before a backup")),
      new(Sort.Fixed, Say("Albums partagés : nombre de photos par participant", "Shared albums: number of photos per contributor")),
    ]),
    new("4.0.0", new(2026, 12, 18),
    [
      new(Sort.New, Say("Connexion par clé d'accès (passkey), sur le web et l'application mobile", "Sign-in with a passkey, on the web and in the mobile app"), Strong: true),
      new(Sort.New, Say("Aperçus HDR en JPEG ou JPEG XL, photos RAW comprises", "HDR previews in JPEG or JPEG XL, camera raws included"), Strong: true),
      new(Sort.New, Say("Notifications par Apprise : Signal, ntfy, Discord, Telegram et d'autres", "Notifications through Apprise: Signal, ntfy, Discord, Telegram and others"), Strong: true),
      new(Sort.New, Say("Étiquettes ajoutées ou retirées sur plusieurs photos à la fois", "Tags added to or removed from several photos at once")),
      new(Sort.New, Say("Albums épinglés en haut de la liste", "Albums pinned to the top of the list")),
      new(Sort.New, Say("Envoi d'un fichier repris là où il s'est arrêté", "Upload of a file resumed where it stopped")),
      new(Sort.New, Say("Outil de géolocalisation : filtre par coordonnées", "Geolocation tool: filter by coordinates")),
      new(Sort.New, Say("Application mobile : images AVIF", "Mobile app: AVIF images")),
      new(Sort.New, Say("Réglages d'administration par variables d'environnement", "Administration settings through environment variables")),
      new(Sort.New, Say("FUTO Backups, sauvegarde en ligne (absente d'Immich Windows Edition)", "FUTO Backups, online backup (not in Immich Windows Edition)")),
      new(Sort.Better, Say("Bibliothèques externes : analyse jusqu'à 14 fois plus rapide, avec moins de mémoire", "External libraries: scan up to 14 times faster, with less memory"), Strong: true),
      new(Sort.Better, Say("PostgreSQL 19", "PostgreSQL 19")),
      new(Sort.Better, Say("Recherche par contenu : nouveau modèle pour les nouvelles installations", "Smart search: new model for new installations")),
      new(Sort.Better, Say("Recherche des photos sans note", "Search for photos without a rating")),
      new(Sort.Better, Say("Espace occupé affiché, même sans quota", "Space used shown, even without a quota")),
      new(Sort.Better, Say("Bibliothèques externes : nom d'origine gardé au téléchargement", "External libraries: original name kept when downloading")),
      new(Sort.Better, Say("Miniatures : taille 360p", "Thumbnails: 360p size")),
      new(Sort.Fixed, Say("Vidéos à cadence variable : durée de chaque image gardée à la conversion", "Videos with a variable frame rate: timing of each picture kept when converted")),
      new(Sort.Fixed, Say("Vidéos MP4 fragmentées", "Fragmented MP4 videos")),
      new(Sort.Fixed, Say("Photos RAW : dimensions et aperçu intégré", "Camera raws: dimensions and embedded preview")),
      new(Sort.Fixed, Say("Dossiers surveillés : fichiers supprimés mis à la corbeille", "Watched folders: deleted files moved to the trash")),
      new(Sort.Fixed, Say("Miniatures des visages après une rotation ou un miroir", "Face thumbnails after a rotation or a mirror")),
      new(Sort.Fixed, Say("Application mobile : photos envoyées en arrière-plan ajoutées aux albums synchronisés", "Mobile app: photos uploaded in the background added to the synced albums")),
      new(Sort.Fixed, Say("iPhone : grands originaux ouverts un par un", "iPhone: large originals opened one at a time")),
      new(Sort.Fixed, Say("Chronologie bloquée après la fermeture d'une photo", "Timeline stuck after closing a photo")),
      new(Sort.Safe, Say("Requêtes venues d'un autre site refusées", "Requests coming from another site refused"), Strong: true),
      new(Sort.Safe, Say("Mots de passe masqués dans les journaux", "Passwords hidden in the logs")),
      new(Sort.Safe, Say("Liens de partage : envoi de fichiers désactivé par défaut", "Shared links: uploads off by default")),
      new(Sort.Safe, Say("Mots de passe vides refusés", "Empty passwords refused")),
    ]),
    new("3.4.3", new(2026, 12, 16),
    [
      new(Sort.Safe, Say("Faille critique : un fichier envoyé pouvait exécuter du code sur le serveur", "Critical flaw: an uploaded file could run code on the server"), Strong: true),
    ]),
    new("3.4.2", new(2026, 11, 18),
    [
      new(Sort.Fixed, Say("Recherche : marques d'appareil inconnues en double", "Search: unknown camera makes listed twice")),
      new(Sort.Fixed, Say("Diaporama : bouton de lecture caché sans défilement automatique", "Slideshow: play button hidden without autoplay")),
      new(Sort.Fixed, Say("Rapports d'intégrité : téléchargement", "Integrity reports: download")),
      new(Sort.Fixed, Say("Conversion vidéo par VAAPI : couleurs", "Video conversion with VAAPI: colors")),
    ]),
    new("3.4.1", new(2026, 11, 11),
    [
      new(Sort.Better, Say("Liens de partage plus rapides", "Faster shared links"), Strong: true),
      new(Sort.Fixed, Say("Fichiers .hif reconnus comme HEIF", "Files in .hif recognized as HEIF")),
      new(Sort.Fixed, Say("État des files de traitement", "State of the job queues")),
      new(Sort.Fixed, Say("Recherche avancée : filtres d'appareil mis en évidence", "Advanced search: camera filters highlighted")),
    ]),
    new("3.4.0", new(2026, 11, 10),
    [
      new(Sort.New, Say("JPEG XL pour les miniatures et les aperçus", "JPEG XL for thumbnails and previews"), Strong: true),
      new(Sort.New, Say("Étiquettes dans l'application mobile", "Tags in the mobile app"), Strong: true),
      new(Sort.New, Say("Automatisations : déclenchées par le texte lu dans une image", "Workflows: triggered by the text read in a picture")),
      new(Sort.New, Say("Automatisations : filtre sur une donnée EXIF présente ou absente", "Workflows: filter on an EXIF field that is present or missing")),
      new(Sort.Better, Say("Albums et liens de partage : photos chargées à mesure", "Albums and shared links: photos loaded as needed")),
      new(Sort.Better, Say("Marque de l'appareil : plus de nom en double", "Camera make: no more repeated name")),
      new(Sort.Better, Say("Raccourcis clavier sur la page d'une personne", "Keyboard shortcuts on the page of a person")),
      new(Sort.Better, Say("Touche F : favori sur toute la sélection", "F key: favorite for the whole selection")),
      new(Sort.Fixed, Say("Recherche par contenu : photos retouchées prises en compte", "Smart search: edited photos included")),
      new(Sort.Fixed, Say("Photos animées : vidéo supprimée par erreur avec un fichier absent", "Live photos: video deleted by mistake along with a missing file")),
      new(Sort.Fixed, Say("Téléchargement interrompu en changeant de photo", "Download interrupted when moving to another photo")),
      new(Sort.Fixed, Say("Application mobile : ouverture sans réseau", "Mobile app: opening without a network")),
      new(Sort.Safe, Say("Liens de partage : membres de l'album et données masquées non visibles", "Shared links: album members and hidden data not visible"), Strong: true),
      new(Sort.Safe, Say("Photos verrouillées d'un partenaire exclues de la recherche", "Locked photos of a partner left out of the search")),
      new(Sort.Safe, Say("Politique de sécurité du contenu renforcée", "Stricter content security policy")),
      new(Sort.Safe, Say("Liens symboliques : plus suivis", "Symbolic links: no longer followed")),
    ]),
  ];
}
