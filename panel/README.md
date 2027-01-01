# Le panneau : `panel\ImmichWindowsEditionPanel.exe`

WPF sur .NET 10, thème Fluent de Windows 11, clair ou sombre selon le système, formes arrondies et couleurs d'Immich. Aucun paquet tiers. L'icône l'ouvre à la demande ; une fois fermé, il n'existe plus.

Il ne connaît que le [canal de l'hôte](../host/README.md#le-canal) : tout ce qu'il montre en vient, tout ce qu'il change y passe. Une panne du panneau ne touche donc jamais le serveur.

## Construire et vérifier

```powershell
$env:NUGET_PACKAGES = 'C:\iwe\nuget'
$env:DOTNET_CLI_TELEMETRY_OPTOUT = '1'
$env:DOTNET_CLI_HOME = 'C:\iwe\claude\dotnet-home'
$env:DOTNET_GENERATE_ASPNET_CERTIFICATE = 'false'
$dotnet = 'C:\iwe\tools\dotnet\dotnet.exe'
& $dotnet build panel --artifacts-path C:\iwe\build\dotnet
& $dotnet run --project tests\panneau --artifacts-path C:\iwe\build\dotnet -- C:\iwe\build\captures
& $dotnet publish panel -c Release --artifacts-path C:\iwe\build\dotnet
```

Sans `DOTNET_GENERATE_ASPNET_CERTIFICATE`, la première exécution de .NET ajoute un certificat de développement « localhost » au compte Windows.

Un avertissement est une erreur. La version publiée contient son propre .NET : l'utilisateur n'a rien à installer.

Le banc `tests/panneau` ouvre la vraie fenêtre hors de l'écran, face à un faux hôte. Il clique dans chaque page, compare les ordres envoyés à ceux attendus, vérifie la taille des caractères et les liaisons, mesure les espaces entre les cadres, cherche les textes restés dans l'autre langue, les chiffres coupés, les boutons sans intitulé et tout ce qui se clique sans montrer la main, et enregistre chaque page. Suivi de `clair`, `sombre`, `light` ou `dark`, il s'en tient à un thème et à une langue : lancés ensemble, les quatre finissent en moins d'une minute. **Les images se regardent** : un banc vert ne dit rien d'un texte coupé ni d'un alignement. Avec `--instance` et `--data`, il visite une vraie installation sans rien y changer.

## Où trouver quoi

| Fichier | Rôle |
|---|---|
| `Program.cs`, `Place.cs` | Un seul panneau par installation ; quel hôte, quelles données |
| `MainWindow.xaml` | Menu, titre, annonces, questions par-dessus la fenêtre |
| `PageBase.cs` | Ce que partagent les pages : enregistrer, confirmer, demander un secret, signaler un refus |
| `Pages/` | Une page par entrée du menu |
| `Host.cs`, `Session.cs` | Le canal ; l'état relu toutes les deux secondes et les ordres |
| `Status.cs`, `Settings.cs` | Les mêmes noms que `host/src/status.rs` et `host/src/settings.rs` |
| `Feed.cs` | Recherche, téléchargement et vérification d'une mise à jour signée. `--latest` en écrit le numéro sans ouvrir de fenêtre, pour l'hôte |
| `Controls/`, `Styles.xaml` | Ligne de réglage et leur groupe, tuile, courbe, bandeau, question ; le logo, toutes les couleurs et mesures |
| `Format.cs` | Tailles, dates, pluriels, phrases |
| `Speech.cs` | Français ou anglais |
| `Releases.cs` | Notes de version, dans les deux langues |

## Règles de la maison

- **La page ne garde rien.** Après un ordre, elle remontre ce que l'hôte répond, y compris quand il refuse. Un réglage changé ailleurs, par une restauration, se voit aussi : l'hôte compte les changements dans `settingsChanges`. Seule exception, le texte qu'on est en train de taper : `controls:Field` le garde jusqu'à « Enregistrer » ou jusqu'à ce qu'on quitte la page.
- **Une réponse tardive ne compte pas.** Ce qui attend le réseau s'annule avec `Dialog.Stopped` ou porte un numéro, comme la recherche de mises à jour. « Annuler » ne reste actif pendant un travail que si ce travail s'interrompt vraiment (`Stoppable`).
- **Rien ne se lance dans le dos.** Un installateur reçu pendant qu'on lit une autre page attend un clic.
- **Un réglage nouveau** : le champ dans `settings.rs`, le même dans `Settings.cs`, une ligne `controls:Setting` dans la page, une vérification dans `tests/panneau/Captures.cs`.
- **Couleurs du thème seulement**, par `DynamicResource`. Une couleur écrite en dur casse le mode sombre ou le contraste élevé. Le bleu d'Immich ne fait pas exception : `Styles.xaml` remplace les sept teintes d'accent de Windows (`SystemColors.AccentColor…`), et tout le thème suit. Seules les cinq couleurs de pétales, derrière une icône blanche, sont fixes.
- **Arrondis** : boutons en gélule, cadres à 18, questions à 26. Des lignes de réglage qui se suivent vont dans un `controls:Group`, qui accorde leurs coins et leurs écarts.
- **Espaces** : une page est un `controls:Flow`. 12 points entre deux cadres, 28 au-dessus d'un intertitre, 4 dans un groupe. Aucune marge à la main entre deux cadres : le banc la refuse.
- **Marge** : le bloc principal est à 10 points du haut, de la droite et du bas. Le banc le mesure dans chaque capture.
- **Curseur** : `App.xaml.cs` donne la main à tous les boutons, menus et listes d'un coup. Un nouvel élément cliquable qui n'est pas un bouton la demande par `Cursor="Hand"`.
- **Textes** : courts et factuels, dans les deux langues là où ils servent, `{local:Say 'Ouvrir', 'Open'}` ou `Say("Ouvrir", "Open")`. Pas de phrase d'explication : le mode d'emploi est là pour cela.
- **Lecteurs d'écran** : un bouton « Modifier… » porte en plus l'intitulé de sa ligne, ce que `Setting` fait de lui-même. Un bouton n'est pas détruit par son propre clic, sinon le clavier perd sa place. Une case ou un bouton à deux états s'écoute par `Checked` et `Unchecked` : un lecteur d'écran le bascule sans envoyer de clic.
- **Une nouvelle version** commence par ses notes, en tête de `Releases.cs`. Le banc refuse que la première ne soit pas celle de `installer/release.txt`.
- **Une question destructrice** dit ce qui sera perdu, et son bouton porte le verbe, jamais « OK ».
- **Pièges de WPF déjà rencontrés** : la langue se change après le chargement du thème, sinon des textes restent à 12 points sans rien dire (`App.xaml.cs`) ; `_` dans un texte de bouton devient un raccourci ; une liaison ratée n'apparaît que dans la trace, que le banc lit ; un menu hérite de la police de son bouton, donc une police d'icônes se pose sur l'icône seule, sinon le menu n'affiche que des carrés.
