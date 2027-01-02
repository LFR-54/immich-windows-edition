<p align="center">
  <img src="docs/guide/images/logo.svg" width="128" height="128" alt="">
</p>

<h1 align="center">Immich Windows Edition</h1>

<p align="center"><a href="README.md">English</a> · <b>Français</b></p>

<p align="center">
  <b>Votre serveur de photos Immich, en natif sous Windows 11.</b>
</p>

<p align="center">
  <a href="https://github.com/LFR-54/immich-windows-edition/releases/latest"><img alt="Dernière version" src="https://img.shields.io/github/v/release/LFR-54/immich-windows-edition?label=version&color=4250AF"></a>
  <img alt="Windows 11, x64" src="https://img.shields.io/badge/Windows-11%20·%20x64-0078D4">
  <img alt="Basé sur Immich 4.0.1" src="https://img.shields.io/badge/Immich-4.0.1-4250AF">
  <a href="LICENSE"><img alt="Licence AGPL-3.0" src="https://img.shields.io/badge/licence-AGPL--3.0-2EA44F"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/home-dark.png">
    <img src="docs/images/fr/home-light.png" width="920" alt="Page Accueil du panneau : serveur en marche, mémoire, processeur, place libre, dernière sauvegarde et dernière copie">
  </picture>
</p>

Immich Windows Edition fait tourner le serveur [Immich](https://immich.app) directement sur votre PC : un installateur, une icône près de l'horloge et un panneau de contrôle. Ni Docker, ni WSL, ni machine virtuelle. On l'utilise dans un navigateur ou avec l'application mobile Immich, comme n'importe quel serveur Immich.

> [!NOTE]
> Projet non officiel, sans lien avec l'équipe d'Immich ni avec FUTO. Pour un problème avec cette édition, [ouvrez un ticket ici](https://github.com/LFR-54/immich-windows-edition/issues), pas sur le dépôt d'Immich.

## Fonctions

- **Le vrai serveur Immich.** Le même site, les mêmes applications mobiles et la même base de données qu'Immich 4.0.1.
- **Un seul installateur.** PostgreSQL, Valkey, FFmpeg et Node sont fournis. L'installation ne demande pas de droits d'administrateur.
- **Près de l'horloge.** Ouvrir, démarrer, arrêter ou redémarrer le serveur, ou suspendre les travaux de fond, depuis la zone de notification.
- **Des ressources maîtrisées.** Limites de processeur et de mémoire, heures de travail, et pause automatique quand le PC manque de mémoire ou de place.
- **Une sauvegarde par jour.** Albums, visages, comptes et réglages chaque nuit, et avant chaque mise à jour. À restaurer depuis le panneau, ou à exporter, chiffrée, vers un autre PC.
- **Une copie ailleurs.** Photos et sauvegardes copiées chaque jour sur un autre disque, ou sur un cloud monté comme un disque.
- **Des mises à jour signées.** Trouvées et installées depuis le panneau. La nouvelle version est d'abord essayée ; si elle échoue, la précédente revient avec vos données.
- **Clouds et NAS.** Un dossier de RaiDrive ou d'un disque réseau devient une bibliothèque externe. Les originaux ne sont jamais modifiés, et le programme en lit le moins possible.
- **Des photos rangées sur un cloud.** Ce que vous envoyez à Immich, et les vidéos converties, peuvent vivre sur ce disque. Le PC n'en garde qu'un cache, dont vous choisissez la taille.
- **Une vue claire de ce qui se passe.** Chaque étape d'un démarrage, d'un arrêt ou d'une mise à jour, avec sa durée.
- **Repartir de zéro.** Immich se réinitialise depuis Réglages, après une sauvegarde, en gardant ou non les photos.
- **Des alertes Windows.** Disque presque plein, copie incomplète, nouvelle version.
- **Français ou anglais.** Au choix à l'installation, puis à tout moment dans Réglages.
- **Privé.** Pas de compte en ligne, pas de serveur intermédiaire, pas de télémétrie.

## Ce qu'il contient

| Partie | Version |
| --- | --- |
| **Serveur et site** | Immich 4.0.1, avec les [correctifs Windows](server/patches) |
| **Base de données** | PostgreSQL 19, pgvector 1.0 |
| **File de travaux** | Valkey 9.1.5 |
| **Photos et vidéos** | libvips, ExifTool, jellyfin-ffmpeg 8.1.3-2 |
| **Visages et recherche par description** | Python 3.14 et ONNX Runtime, éteints tant que vous ne les activez pas |

## Captures d'écran

<table>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/setup-dark.png">
  <img src="docs/images/fr/setup-light.png" alt="Installateur : dossier des données, dossier du programme, démarrage avec Windows">
</picture>
      <p align="center"><b>Installateur</b><br><sub>Une seule page, en français ou en anglais</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/start-dark.png">
  <img src="docs/images/fr/start-light.png" alt="Page Accueil pendant le démarrage d'Immich">
</picture>
      <p align="center"><b>Démarrage</b><br><sub>Chaque étape d'un démarrage ou d'un arrêt, avec sa durée</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/resources-dark.png">
  <img src="docs/images/fr/resources-light.png" alt="Page Ressources">
</picture>
      <p align="center"><b>Ressources</b><br><sub>Processeur et mémoire sur dix minutes, limites et heures de travail</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/backups-dark.png">
  <img src="docs/images/fr/backups-light.png" alt="Page Sauvegardes">
</picture>
      <p align="center"><b>Sauvegardes</b><br><sub>Sauvegarde du jour, copie sur un autre disque ou un cloud, restauration</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/sharing-dark.png">
  <img src="docs/images/fr/sharing-light.png" alt="Page Partage">
</picture>
      <p align="center"><b>Partage</b><br><sub>Adresses, réseau local, application mobile et accès à distance</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/notes-dark.png">
  <img src="docs/images/fr/notes-light.png" alt="Page Notes de version">
</picture>
      <p align="center"><b>Notes de version</b><br><sub>Ce qui change dans chaque version, dans le programme</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/updates-dark.png">
  <img src="docs/images/fr/updates-light.png" alt="Page Mises à jour">
</picture>
      <p align="center"><b>Mises à jour</b><br><sub>Recherche chaque jour, et retour possible à la version précédente</sub></p>
    </td>
    <td width="50%" align="center" valign="top">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/restore-dark.png">
  <img src="docs/images/fr/restore-light.png" alt="Restauration d'une sauvegarde">
</picture>
      <p align="center"><b>Restaurer une sauvegarde</b><br><sub>La base actuelle est d'abord sauvegardée</sub></p>
    </td>
  </tr>
</table>

Les courbes viennent d'un vrai serveur : dix minutes, pendant lesquelles il a reçu 40 photos, 10 RAW et 4 vidéos. Les autres valeurs sont des exemples.

## Configuration requise

- Windows 11, 64 bits.
- 2 Go d'espace disque pour le programme et 3 Go pour les données, plus la place de vos photos.
- 0,5 à 1 Go de mémoire pour le serveur au repos, davantage quand il convertit des vidéos ou analyse des photos.
- [Visual C++ (x64)](https://learn.microsoft.com/fr-fr/cpp/windows/latest-supported-vc-redist), seulement pour les visages et la recherche par description. S'il manque, le panneau propose de le télécharger.

## Installation

1. Téléchargez `Immich-Windows-Edition-4.0.1.1-x64.exe` dans la [dernière version](https://github.com/LFR-54/immich-windows-edition/releases/latest) et lancez-le.
2. Windows peut dire qu'il a protégé votre ordinateur : il ne connaît pas encore ce programme. Cliquez sur **Informations complémentaires**, puis sur **Exécuter quand même**.
3. Choisissez votre langue, puis où ranger les données : un disque NTFS de ce PC, pas un cloud ni un disque réseau. Les photos pourront partir sur un cloud ensuite.

La version 4.0.1.1 est plus récente que la 4.0.1-5 et la 4.0.1.6 : le dernier numéro repart de 1 avec elle. Ces deux versions ne la voient pas dans **Mises à jour**. Lancez une fois son installateur par-dessus : votre photothèque reste en place.

## Premiers pas

1. Cliquez sur l'icône Immich près de l'horloge : le panneau s'ouvre.
2. Cliquez sur **Créer le compte**. Ce premier compte est l'administrateur. Tant qu'il n'existe pas, Immich reste fermé au réseau local.
3. Pour l'utiliser depuis un téléphone, activez **Autres appareils du réseau** dans la page **Partage**, puis tapez dans l'application Immich l'adresse **Réseau local**.
4. Dans la page **Sauvegardes**, choisissez un **Dossier de la copie** sur un autre disque ou un cloud. Sans copie, une panne de disque emporte vos photos.

Le [guide d'utilisation](docs/guide/index.html) explique le reste. Il s'ouvre depuis **Réglages**, **Mode d'emploi**.

## Photos sur un cloud ou un NAS

Montez le cloud comme un disque, avec RaiDrive par exemple. Il peut alors servir de deux façons, ensemble ou non.

**Montrer les photos qui y sont déjà.** Dans Immich, ouvrez **Administration**, **Bibliothèques externes**, **Créer une bibliothèque**, et ajoutez un dossier de ce disque. Le programme :

- lit l'aperçu contenu dans les RAW et le début des vidéos quand il le peut, au lieu des fichiers entiers ;
- ne modifie et n'efface jamais un original, même quand la photo est supprimée dans Immich ;
- garde les miniatures visibles quand le disque est débranché.

**Y ranger ce que vous envoyez à Immich.** Dans **Réglages**, sous **Photos et vidéos**, choisissez le **Dossier de stockage**.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/fr/storage-dark.png">
  <img src="docs/images/fr/storage-light.png" alt="Réglages : dossier de stockage, fichiers à envoyer, cache sur ce PC">
</picture>
</p>

Le programme :

- garde d'abord une nouvelle photo ou une vidéo convertie sur le PC, pour qu'elle se regarde tout de suite, puis l'envoie, la relit et la compare ;
- ne libère la place sur le PC qu'ensuite, quand le cache dépasse la taille choisie ;
- garde la base de données et les petites miniatures sur le PC, et copie les sauvegardes du jour sur le disque, ou dans le dossier de la copie s'il y en a un ;
- efface aussi du disque ce que vous supprimez pour de bon dans Immich ;
- continue quand le disque est absent ; les originaux reviennent avec lui.

Avec cette deuxième façon, le disque contient le seul exemplaire de vos photos. Pour en garder un deuxième, choisissez un dossier d'un autre cloud dans **Sauvegardes** : tout y est copié, même ce qui a déjà quitté le PC. Le programme vérifie ce que le disque lui rend. Il ne peut pas savoir quand RaiDrive a fini d'envoyer un fichier dans le cloud.

## Accès à distance

N'ouvrez pas le port d'Immich sur votre box. La page **Partage** donne la ligne à copier pour [Tailscale](https://tailscale.com), [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/) ou [Caddy](https://caddyserver.com), qui chiffrent la connexion.

## À savoir

- Immich démarre à l'ouverture de votre session Windows et s'arrête quand vous la fermez.
- Les vidéos sont converties par le processeur. Aucune carte graphique n'est utilisée.
- FUTO Backups, le module de sauvegarde d'Immich, est retiré : il ne fonctionne pas sous Windows et sa licence n'est pas commerciale.
- Les modèles de reconnaissance des visages qu'Immich télécharge sont réservés à la recherche non commerciale.

## Désinstallation

Ouvrez **Paramètres › Applications › Applications installées** dans Windows et désinstallez Immich Windows Edition. Vos photos, albums et sauvegardes restent sur le disque, sauf si vous demandez à les effacer : il faut alors confirmer deux fois.

## Compilation

| Dossier | Contenu |
| --- | --- |
| [server](server/README.md) | Correctifs Windows du serveur et du site d'Immich |
| [ml](ml/README.md) | Visages et recherche par description |
| [host](host/README.md) | Icône et superviseur, en Rust |
| [panel](panel/README.md) | Panneau de contrôle, en C# et WPF |
| [installer](installer/README.md) | Installateur et outils de publication |
| [tests](tests) | Bancs d'essai, qui lancent de vraies installations |
| [docs/guide](docs/guide) | Guide d'utilisation fourni avec le programme |

Compilez-les dans cet ordre, avec des outils portables : Node 26.15.1, pnpm, MSYS2 (CLANG64), Rust pour `x86_64-pc-windows-gnullvm`, le SDK .NET 10 et Inno Setup 7.1.1. Chaque dossier explique ses commandes. Ces pages sont en anglais.

## Contributeurs

- **[LFR-54](https://github.com/LFR-54)** : l'idée, les décisions et les essais sur un vrai serveur.
- **[Claude](https://github.com/claude)**, d'Anthropic : le superviseur, le panneau, le stockage sur un cloud et leurs essais.
- **[Codex](https://github.com/codex)**, d'OpenAI : les correctifs du serveur, la reconnaissance d'images, l'installateur et les essais du site.

## Fait avec l'IA

Le code, les essais et la documentation de cette édition sont écrits par deux modèles d'IA, qui relisent aussi le travail l'un de l'autre. LFR-54 décide de ce qu'elle fait, et s'en sert.

| Modèle | Temps de travail |
| --- | --- |
| **Claude Opus 5.6** | environ 30 heures |
| **GPT-6.3 Astra** | environ 16 heures |

Ces temps viennent des journaux de session, du début du projet à la version 4.0.1.1. Les pauses de plus de 15 minutes ne sont pas comptées.

## Licence

Immich Windows Edition est sous [AGPL-3.0](LICENSE), comme Immich. [SOURCES.md](SOURCES.md) indique où trouver le code source de chaque composant, et leurs licences sont dans le dossier `licences` du programme.

Le nom et le logo Immich appartiennent à [FUTO](https://futo.org). Ils désignent ici le logiciel que cette édition fait tourner.
