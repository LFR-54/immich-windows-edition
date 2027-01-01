# L'hôte : `ImmichWindowsEdition.exe`

Un seul programme Rust, trois dépendances (`serde`, `serde_json`, `windows`). Il affiche l'icône, démarre et surveille PostgreSQL, Valkey, les deux rôles d'Immich et l'IA, applique les limites, sauvegarde, met à jour. Au repos il occupe 2,4 Mio.

## Construire et vérifier

Chaîne : MSYS2 CLANG64 et Rust 1.101, cible `x86_64-pc-windows-gnullvm`. Aucun Visual Studio.

```powershell
$env:PATH = 'C:\iwe\msys64\clang64\bin;' + $env:PATH
$env:CARGO_HOME = 'C:\iwe\cargo'
cargo test
cargo build --release --target-dir C:\iwe\build\target-host
```

`ImmichWindowsEdition.exe --help` donne toutes les commandes. `--root` et `--data` désignent un autre programme ou d'autres données : deux dossiers de données sont deux installations, qui ne se gênent pas.

## Où trouver quoi

| Fichier | Rôle |
|---|---|
| `main.rs`, `cli.rs`, `tray.rs`, `panel.rs` | Entrées : ligne de commande, icône et menu, ouverture du panneau |
| `stack.rs`, `stack/upkeep.rs`, `stack/errands.rs` | Superviseur, sur un seul fil : ordre de démarrage, santé, reprises, pauses, alertes ; sauvegardes, restaurations, mises à jour ; ce qui part seul une fois par jour |
| `process.rs`, `job.rs` | Lancement d'un processus, groupes Windows et leurs plafonds |
| `machine.rs`, `drives.rs`, `firewall.rs`, `autostart.rs` | Ce que dit Windows : mémoire, processeur, place libre, disques, pare-feu, démarrage |
| `postgres.rs`, `valkey.rs`, `immich.rs`, `ml.rs` | Un fichier par service : réglages, environnement, signes de vie |
| `pipe.rs`, `status.rs`, `settings.rs` | Canal nommé, état publié, réglages |
| `language.rs` | Français ou anglais |
| `backup.rs`, `crypto.rs`, `update.rs` | Sauvegarde, export chiffré, passage d'une version à l'autre |
| `copies.rs`, `swap.rs` | Copie des photos et des sauvegardes vers un autre dossier ; remplacement d'un fichier sans jamais perdre l'ancien |
| `secrets.rs`, `access.rs`, `logs.rs` | Mots de passe internes, droits des dossiers, journaux sans secret |
| `layout.rs`, `alias.rs`, `files.rs`, `json.rs`, `http.rs`, `digest.rs`, `product.rs` | Emplacements, chemins sans accent pour PostgreSQL, petits outils |

Un programme se lance toujours par `process.rs`, jamais par `std::process::Command` : celui-ci transmet au nouveau venu tout ce que l'hôte tient ouvert à cet instant, et un tube dont une copie reste chez un autre ne se ferme plus. La 4.0.1.4 ne démarrait pas pour cette raison.

## Le canal

Une ligne JSON par demande, une par réponse, sur `\\.\pipe\vitrine-<empreinte du dossier de données>`, réservé au compte Windows de l'utilisateur.

« vitrine » est le premier nom du projet. Il reste dans ce canal, dans le rôle PostgreSQL, dans `config\vitrine.json`, dans les variables `VITRINE_…` et dans les événements `@vitrine` du serveur : les données et les versions déjà installées en dépendent. `src/product.rs` sépare ce nom interne de celui que l'on voit.

```json
{"cmd":"save","settings":{"limits":{"cpuPercent":40}}}
{"ok":true,"data":null}
```

L'icône, le panneau, la ligne de commande et les essais passent tous par là. Les commandes sont dans `execute` (`pipe.rs`), l'état dans `status.rs`, les réglages dans `settings.rs`. Le panneau en reprend les noms : `panel/Status.cs` et `panel/Settings.cs`.

L'échange avec le serveur Immich est décrit dans [server/README.md](../server/README.md).

## La copie des photos

`copy.folder` reçoit chaque jour, après la sauvegarde, les photos envoyées à Immich et les sauvegardes. Vignettes et vidéos converties n'y vont pas : Immich les refait.

- **Un processus à part.** L'hôte relance son propre programme avec `copy-files`. Un cloud qui ne répond plus ne bloque que lui, et l'hôte l'arrête après deux heures de silence. Il travaille en priorité basse.
- **Une photo supprimée dans Immich reste là-bas.** Seules s'effacent les anciennes sauvegardes automatiques, une fois par semaine, et seulement quand toute la copie a réussi.
- **La liste `config\copie.liste`** retient ce qui a été copié : chaque jour, seules les nouveautés touchent au cloud. Une fois par semaine, et à la demande, tout le dossier est relu et ce qui manque revient. Un fichier refusé y est marqué et retenté chaque jour. Une relecture interrompue, ou une ligne abîmée, fait tout relire. Une liste illisible arrête la copie et se signale : la deviner vide ferait tout renvoyer.
- **Un fichier déjà là n'est jamais ouvert en écriture** (`swap.rs`). Son remplaçant s'écrit à côté, sous un nom tiré au hasard et noté dans `config\copie.encours`, puis prend sa place. Après une coupure, la copie suivante efface ce provisoire ou remet l'ancien ; si elle n'y arrive pas, elle n'écrit rien à cette place et le signale. Un journal illisible arrête tout : lui seul sait où l'ancien fichier est à l'abri. Un fichier en lecture seule n'est pas remplacé, et se signale.
- **Un fichier coupé** garde une taille plus petite que l'original : il est repris la fois suivante.
- **Un fichier qui change pendant sa copie** est repris à la fin, pendant cinq minutes. S'il change encore, la copie est dite incomplète.
- **Une sauvegarde arrive dans un dossier neuf.** Elle est vérifiée par son empreinte avant de partir, et son bordereau arrive en dernier, d'un bloc. Un dossier de ce nom déjà là n'est jamais rempli : il se signale, sauf s'il est vide. Interrompue, elle est effacée puis refaite, à condition que le fichier de preuve au nom tiré au hasard, posé à sa création, y soit encore : un dossier créé par quelqu'un d'autre sous le même nom n'est pas touché. À la fin, toutes celles d'ici doivent être là-bas, entières.
- **Avant d'en effacer une ancienne**, toutes celles à garder sont relues en entier, ici comme là-bas. Une abîmée ne compte pas et se signale. Relire sept sauvegardes sur un cloud demande de les télécharger : cela n'arrive donc qu'une fois par semaine, et il s'en accumule jusque-là. Celles qui sont encore ici n'y sont pas effacées. Ce qui peut être réparé l'est d'abord ; une seule réparation manquée suspend l'effacement. Le bordereau part en dernier, pour qu'un effacement interrompu se termine la fois suivante.
- **Une seule copie à la fois**, par `config\copie.verrou`.
- **Une photo qui ne passe pas ne retient pas les sauvegardes** : mieux vaut une base loin d'ici, à laquelle manque une photo, que pas de base. La copie est dite incomplète et aucune ancienne sauvegarde ne s'efface.
- **Là-bas, une photo se vérifie par sa présence et sa taille**, pas par son contenu : relire toute la photothèque reviendrait à la télécharger. La date, elle, sert à voir ce qui a changé ici. Une photo abîmée là-bas sans changer de taille passe inaperçue.
- **Les liens et les jonctions ne sont pas suivis**, ni à l'aller, ni là-bas. Ils sont signalés, et un dossier de copie qui mène aux données ou aux sauvegardes est refusé. Le contrôle se répète avant chaque fichier écrit. Seul `media`, ici, peut être une jonction : c'est ainsi qu'on déplace ses photos sur un autre disque.
- **Un dossier absent n'est jamais créé**, même s'il disparaît en pleine copie : une lettre de lecteur qui manque ne remplit pas le disque de Windows.
- **Un disque presque plein fait attendre**, une heure au plus : un cloud garde sur place ce qu'il n'a pas encore envoyé.

## La recherche d'une nouvelle version

Une fois par jour, l'hôte lance `panel\ImmichWindowsEditionPanel.exe --latest`. Le panneau vérifie la signature et répond par un numéro ; l'hôte l'annonce une seule fois et le garde dans `config\recherche.json`. L'adresse est `Product.Feed`, dans `panel/Place.cs`.

Sauvegarde, copie et recherche attendent dix minutes après l'ouverture : au démarrage de Windows, la machine a déjà assez à faire.

## Les deux langues

Chaque texte s'écrit dans les deux langues à l'endroit où il sert : `pick("Arrêté", "Stopped")`, ou `say!("port {port} occupé", "port {port} in use")` quand il contient des valeurs. Aucun fichier de traduction à tenir à côté. Le réglage `language` vaut `fr` ou `en` ; sans lui, l'hôte prend la langue d'affichage de Windows, et l'anglais si ce n'est pas le français. Le changement est immédiat et ne redémarre rien ; une panne ou une annonce déjà affichée garde sa langue. Une restauration suit la langue de la sauvegarde, et garde l'actuelle si elle n'en contient pas. L'interface web d'Immich a son propre réglage.

## Réglages sans page dans le panneau

Ils se changent dans `config\vitrine.json`, ou par `ImmichWindowsEdition.exe set chemin=valeur` pendant que l'hôte tourne.

| Réglage | Défaut | Effet |
|---|---:|---|
| `limits.minCommitMb` | 2048 | Pause des traitements sous cette mémoire encore engageable |
| `limits.minDiskMb` | 5120 | Même pause sous cette place libre, sur le disque des données ou celui de Windows, avec une alerte |
| `ports.postgres`, `ports.valkey`, `ports.ml` | 22832 à 22834 | Ports internes, toujours sur `127.0.0.1` |
| `update.feed` | vide | Autre endroit où chercher les versions, adresse `https` ou dossier. Sert aux essais |

`config\immich.json`, s'il existe, fige la configuration d'Immich comme le fait `IMMICH_CONFIG_FILE`.

## Les icônes

`assets/immich-logo.svg` est le logo officiel, copié tel quel depuis `design/` dans les sources d'Immich. `assets/make-icons.mjs` en tire les cinq `.ico` du programme et les deux images de l'installateur. Une couleur ou une pastille se change dans ce script, jamais dans une image.

```powershell
$env:PATH = 'C:\iwe\msys64\clang64\bin;' + $env:PATH
node host\assets\make-icons.mjs C:\iwe\msys64\clang64\bin\rsvg-convert.exe C:\iwe\build\icones
```

## Essais

`cargo test` couvre les règles. Les bancs de `tests/hote` lancent la vraie pile dans un dossier neuf, sur `127.0.0.1` et des ports libres, et mesurent processus et mémoire d'après Windows, pas d'après l'hôte.

```powershell
node tests\hote\arret.mjs C:\iwe\build\stage-dev C:\iwe\essai-arret
```

| Banc | Ce qu'il prouve |
|---|---|
| `arret` | Arrêt propre à chaque étape, aucun processus oublié, mot de passe oublié, secrets perdus |
| `limites` | Plafonds de processeur et pauses pendant une vraie conversion 4K |
| `pannes` | Chaque processus tué : retour seul, aucune photo perdue |
| `sauvegardes`, `transport` | Sauvegarder, restaurer, exporter vers une autre machine, refuser un fichier abîmé |
| `copie` | Copie identique à l'octet près, arrêtée, coupée, reprise, cloud débranché ; puis tout perdu, et tout retrouvé |
| `alertes` | Disque presque plein : une seule alerte par épisode, copie en attente |
| `quotidien` | Sauvegarde, copie et recherche partent seules, dans cet ordre, une seule fois. Douze minutes |
| `maj` | Nouvelle version saine adoptée, mauvaise version refusée, retour à la précédente |
| `ouverture` | Icône et panneau ouverts ensemble pendant qu'une mise à jour attend, comme juste après l'installateur |
| `chemins` | Programme et données sous des noms accentués |
| `reseau` | Fermé sans administrateur ou sans règle de pare-feu |
| `icone`, `langue` | L'icône et chaque entrée de son menu ; passage au français ou à l'anglais en pleine marche |
| `ia`, `ia-chutes` | IA à la demande, arrêt après inactivité, reprise après une panne |
| `distant` | Un petit dossier d'un vrai lecteur distant : durées, place prise par son cache, originaux intacts |

Le premier commentaire de chaque fichier donne ses arguments.
