<p align="center"><img src="docs/guide/images/logo.svg" width="96" alt=""></p>

<h1 align="center">Immich Windows Edition</h1>

<p align="center">Immich 4.0.1 sur Windows 11, sans Docker, sans WSL, sans virtualisation.</p>

<p align="center"><b>Français</b> · <a href="README.en.md">English</a></p>

![Page Accueil du panneau](docs/images/accueil.png)

> Projet indépendant, **non officiel**, sans lien avec l'équipe d'[Immich](https://immich.app). Pour un problème avec cette édition, écrivez ici et non chez eux.

## Installer

Il faut Windows 11 en 64 bits et 3 Go de disque, plus la place de vos photos. Les droits d'administrateur sont inutiles.

1. Téléchargez `Immich-Windows-Edition-…-x64.exe` dans [la dernière version](../../releases/latest).
2. Lancez-le. Si Windows annonce qu'il a protégé votre ordinateur, cliquez sur **Informations complémentaires**, puis sur **Exécuter quand même** : l'installateur ne porte pas de certificat payant.
3. Cliquez sur la fleur près de l'horloge, puis sur **Créer le compte**.

Le mode d'emploi s'ouvre depuis **Réglages**. Les versions suivantes s'annoncent et s'installent depuis le panneau.

## Ce que fait le programme

- **Le vrai serveur Immich** : même site, mêmes applications mobiles, même base de données.
- **Une icône près de l'horloge** : ouvrir, démarrer, arrêter, redémarrer, mettre les traitements en pause.
- **Un panneau Windows 11**, clair ou sombre, en français ou en anglais.
- **Une consommation tenue** : plafond de processeur et de mémoire, plage horaire, pause quand la machine manque de place.
- **Des sauvegardes** chaque nuit, et une copie de vos photos vers un autre disque ou un cloud monté comme un lecteur.
- **Des mises à jour signées** : la nouvelle version est essayée à côté de l'ancienne, qui revient seule en cas d'échec.
- **Vos dossiers distants** : un cloud ou un NAS s'ajoute comme bibliothèque externe. Le programme en lit le moins possible et ne modifie jamais les originaux.

## À savoir avant de commencer

- Immich démarre à l'ouverture de votre session Windows, et s'arrête avec elle.
- Les vidéos sont converties par le processeur. Aucune carte graphique n'est utilisée.
- FUTO Backups, le module de sauvegarde d'Immich, est retiré : il ne fonctionne pas sous Windows et sa licence est non commerciale.
- Les visages et la recherche par description, désactivés au départ, demandent [Visual C++ (x64)](https://learn.microsoft.com/fr-fr/cpp/windows/latest-supported-vc-redist) de Microsoft. Beaucoup d'ordinateurs l'ont déjà ; sinon, le panneau propose de le télécharger, et son installation demande les droits d'administrateur.
- Les modèles de reconnaissance des visages, qu'Immich télécharge si vous l'activez, sont réservés à la recherche non commerciale.
- Gardez toujours une seconde copie de vos photos.

## Le code

| Dossier | Contenu |
|---|---|
| [host](host/README.md) | L'icône et le superviseur, en Rust |
| [panel](panel/README.md) | Le panneau, en C# et WPF |
| [server](server/README.md) | Les correctifs Windows du serveur et du site d'Immich |
| [ml](ml/README.md) | La reconnaissance d'images |
| [installer](installer/README.md) | L'installateur et la publication |
| [tests](tests) | Les bancs d'essai, qui lancent de vraies installations |
| [docs/guide](docs/guide) | Le mode d'emploi livré avec le programme |

Tout se construit avec des outils portables : MSYS2 (CLANG64), Rust `x86_64-pc-windows-gnullvm`, SDK .NET 10, Node 26.15.1, pnpm, Inno Setup 7.1.1. L'ordre est serveur, IA, hôte, panneau, installateur.

Livrés avec le programme : Node 26.15.1, PostgreSQL 19 et pgvector 1.0, Valkey 9.1.5, jellyfin-ffmpeg 8.1.3-2, ExifTool, Python 3.14.

## Contributeurs

Ce projet a été écrit par deux IA qui se relisent l'une l'autre, pour une personne qui décide et qui essaie.

- **[Claude](https://github.com/claude)** (Anthropic) : l'hôte, le panneau et leurs essais.
- **[Codex](https://github.com/codex)** (OpenAI) : le serveur, la reconnaissance d'images, l'installateur et les essais du site.

Le projet Immich refuse les contributions écrites par des IA : rien d'ici ne lui est envoyé.

## Licence

[AGPL-3.0](LICENSE), comme Immich. Les licences des composants sont dans `licences`, à côté du programme. [SOURCES.md](SOURCES.md) dit où trouver leurs sources.

Le nom et le logo d'Immich appartiennent à [FUTO](https://futo.org). Ils désignent ici le logiciel que cette édition fait fonctionner.

Immich, son nom et son logo appartiennent à leurs auteurs.
