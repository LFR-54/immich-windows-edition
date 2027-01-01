# Construction de l’installateur

Le dossier assemblé est propre à Windows x64. Le compilateur est [Inno Setup 7.1.1 x64](https://github.com/jrsoftware/issrc/releases/tag/is-7_1_1) en mode portable. Aucun appel réseau dans les scripts d’assemblage.

## Numéro et images

- Le numéro de la version s’écrit dans `release.txt`, et là seulement. Les scripts, l’assistant et les essais le lisent.
- `images/grande.png` et `images/petite.png` portent le logo d’Immich sur fond transparent. Elles sortent de `host/assets/make-icons.mjs`.
- `ChangesAssociations=yes` sans aucune association : c’est la façon dont Inno Setup demande à l’Explorateur de relire les icônes. Sans cela, il garderait l’ancienne après une mise à jour.

## Entrées

- Fournir l’exécutable hôte release, les huit dossiers de version du poste de construction et la base locale des paquets MSYS2 ayant produit les DLL. `-Stage` accepte des jonctions pour chaque composant. Les liens à l’intérieur des composants ne sont pas acceptés. `-Server` remplace la paire `server` et `build` ensemble. Le cache `v8` est toujours reconstruit.
- Fournir le dossier `-Panel` autonome et ses textes de licence pour la livraison complète. Son lien « Mode d’emploi » exige le guide. Une construction de travail peut omettre le panneau en utilisant son propre inventaire d’entrées.
- Pour préparer les outils hors ligne, vérifier la signature Pyrsys B.V. et le SHA-256 `8a5a6711c3766a6e5fb74f280ba0e3551e719ce94538d901fdbd1f8f9920b3f0` de `innosetup-7.1.1-x64.exe`, puis exécuter `/CURRENTUSER /PORTABLE=1 /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP- /NOICONS /DIR=C:\iwe\tools\inno`. [Le script publié](https://github.com/jrsoftware/issrc/blob/is-7_1_1/isportable.iss) désactive la désinstallation et les associations en mode portable.
- Les chemins de construction doivent être courts. Utiliser une destination neuve sur NTFS et un compte utilisateur ordinaire. Le préchauffage démarre réellement PostgreSQL, Valkey et les deux processus Immich sur des ports éphémères de bouclage, avec un dossier de données sous `scratch`. Ce dossier ne doit jamais entrer dans l’installateur.

```powershell
.\installer\build.ps1 -Destination C:\travail\sortie -Panel C:\travail\panneau
```

Le mode `-StageOnly` s’arrête après l’assemblage et le démarrage à froid. `-TrialBuild` crée uniquement « Immich Windows Edition Essai », avec un autre AppId et un nom de démarrage distinct. `test.ps1` utilise exclusivement cette variante pour les installations. Les tests requièrent un dossier neuf, le corpus indiqué et un Python 3.14 pour piloter les fenêtres sur un bureau privé. Les options de la version destinée à l’utilisateur ne comportent aucun commutateur de suppression silencieuse.

```powershell
.\installer\test.ps1 -Bundle C:\travail\sortie\ImmichWindowsEdition -Work C:\travail\essai -Photo C:\corpus\photo.jpg
```

Avec `-Previous <programme>`, la première installation vient d’un programme déjà livré : la mise à jour essayée est alors celle que vivra l’utilisateur, ancien panneau et ancien lanceur compris. Après la mise à jour et après la réparation, les dossiers `panel` et `guide` doivent être identiques, fichier par fichier, à ceux de `-Bundle`.

## Vérification des entrées

Le mode normal vérifie le Node de construction avant de l’exécuter. `assemble.mjs` calcule pour chaque arbre sélectionné le SHA-256 des lignes `chemin_relatif + NUL + sha256_hex + LF`, triées par chemin avec des barres obliques. Les octets de destination sont relus. Toute différence de composant, de licence ou d’inventaire bloque l’étape suivante. Aucun dossier partiellement vérifié ne doit être lancé. `compiler.json` fixe les fichiers du compilateur avant l’appel ISCC. Le contrôle par empreinte suppose que le dépôt et les outils de préparation sont dignes de confiance.

Quand une source évolue, vérifier la provenance et la signature en amont et reconstruire le composant depuis ses sources. Générer séparément un nouveau candidat par `-Freeze -Lock C:\travail\candidat.json` avec les mêmes arguments. Une ancienne référence ne peut pas être écrasée par cette option. Examiner la différence, les origines et les licences avant de remplacer `versions.json`. La fixation des entrées n’établit pas à elle seule une identité octet pour octet des installateurs, notamment à cause du cache V8, des dates et des signatures.

L’inventaire npm combine les paquets physiquement présents et ceux de `server/bundled-packages.json` intégrés au serveur. Les empreintes npm portent sur leurs manifestes. Le contrôle vérifie la présence de chaque avis dans `server/THIRD-PARTY-NOTICES.txt`. Le dossier des licences en contient une copie nommée `serveur-npm.txt`. Le cache V8 se prépare sur les modules regroupés du serveur. L’entrée de vérification est `app/dist/workers/api.mjs`.

Le cache V8 n’est partagé qu’avec les versions construites avec le même Node. Pour vérifier le déplacement, copier l’arbre assemblé dans un autre dossier, puis lancer `node installer/warm.mjs "<copie>" "<données neuves>" verify`. Le diagnostic utilise la trace native de Node pour compter les entrées réellement acceptées, puis démarre l’hôte. Voir [la documentation de Node](https://nodejs.org/api/module.html#moduleenablecompilecacheoptions).

## État de l’installation

- La cible du programme est `{autopf}\Immich Windows Edition` en mode utilisateur et celle des données `%LOCALAPPDATA%\Immich Windows Edition`. `/DATA=...` sert à la première installation. Une mise à jour conserve le chemin existant.
- Jusqu’à la 4.0.1.3, le programme s’appelait « Vitrine ». L’AppId n’a pas changé : une nouvelle version remplace cette installation dans ses dossiers d’origine. L’assistant ferme `Vitrine.exe`, pose les raccourcis au nouveau nom, publie `ImmichWindowsEdition.exe`, puis seulement retire l’ancien exécutable, l’ancienne inscription et les anciens raccourcis : une copie interrompue laisse une installation qui s’ouvre encore. L’ancien programme se reconnaît à l’icône inscrite dans la clé de désinstallation ou à la cible du raccourci du menu Démarrer. Un autre fichier nommé `Vitrine.exe` n’est ni lancé ni effacé. Une photothèque gardée dans `%LOCALAPPDATA%\Vitrine` après une désinstallation est proposée d’office. Un raccourci épinglé à la main dans la barre des tâches est à refaire. Une règle de pare-feu créée sous l’ancien nom reste reconnue.
- Sur une installation existante, les cases « Démarrer avec Windows » et « Créer un raccourci sur le bureau » partent de l’état réel, et non de ce qui avait été coché la première fois. Un démarrage désactivé dans le Gestionnaire des tâches y est décoché. Sans interaction, le démarrage reste comme il est et le raccourci n’est mis à jour que s’il existe.
- L’assistant contrôle les chemins des données et du programme, les deux noms du lanceur, le manifeste et les dossiers de destination avant copie. Il refuse les jonctions, même lorsque leur cible a disparu. Le contrôle préalable porte sur la version qui sera écrite. Le test `test-paths.mjs`, lancé par `test.ps1`, vérifie ces refus dans un répertoire temporaire NTFS. Un autre processus du même compte pourrait encore modifier un chemin après le contrôle.
- Le programme reçoit `quit --data ...` avant une mise à jour. Une sortie en erreur bloque l’installation. Le nouvel arbre versionné est placé à côté de la version active. Le nouveau lanceur est renommé en dernier, suivi du manifeste JSON écrit par fichier temporaire synchronisé puis renommage. Seul `pending` change lors d’une mise à jour. Une réparation garde le manifeste. Une version déjà en attente ou à l’essai est remplacée par une plus récente, jamais par une plus ancienne : une fois le programme fermé, l’hôte annule d’abord l’essai commencé, puis prend la version en attente. Le superviseur tranche le résultat de l’essai.
- Avec Inno Setup 7.1.1, le lanceur démarré par un assistant sans élévation hérite par défaut de RedirectionGuard. Cette protection empêche PostgreSQL de suivre les jonctions privées créées pour les chemins accentués. La directive `RedirectionGuard=no` concerne cet assistant. Le contrôle des jonctions dans les chemins d’installation et de désinstallation reste dans `setup.mjs`. Le banc interroge la politique du processus qui sert son canal de commande après chaque démarrage, y compris les mises à jour. Réévaluer ce choix à chaque changement de compilateur.
- Le lancement intervient dans `ssPostInstall`, après le renommage du lanceur et la publication du manifeste. Inno Setup exécute les entrées ordinaires de `[Run]` trop tôt pour ce schéma. Le banc vérifie l’ordre des deux événements dans le journal puis la réponse HTTP réelle.
- Désinstallation avec `quit` et `cleanup` avant retrait des fichiers. Les données sont conservées en silence. Pour l’effacement interactif, deux confirmations, le chemin, la taille et la marque de propriété sont requis. Une jonction ou un dossier préexistant non identifié empêche l’effacement. Une photothèque se reconnaît à `db\PG_VERSION`. Le fichier de réglages n’existe qu’après une première modification. Si le programme est réinstallé dans un autre dossier, la marque le suit, à condition que le disque de l’ancien réponde et n’ait plus de manifeste.
- Une première copie interrompue se reprend. La copie pose `setup\copie.txt` avant tout le reste, donc après le contrôle des dossiers, et `commit` le retire une fois le manifeste publié. Sans cette marque, un `panel` ou un `guide` préexistant est refusé. Si l’exécutable manque, la réparation et la désinstallation continuent sans lui demander de quitter.
- Aucun service Windows n’est enregistré pour l’application.

## Diffusion

Chaque version publiée porte quatre fichiers : l’installateur, `latest.json`, `latest.json.sig` et `sources-tierces.tar`.

1. **Nos sources.** Le dépôt public et l’archive livrée avec le programme contiennent l’hôte, le panneau, les correctifs d’Immich et les recettes de construction. Le site propose cette archive à tous ses visiteurs, comme le demande l’article 13 de [l’AGPL](https://github.com/immich-app/immich/blob/v4.0.1/LICENSE).
2. **Les sources des autres.** [third-party.json](third-party.json) liste les composants GPL, LGPL, MPL et AGPL livrés, avec l’adresse, la taille et l’empreinte de leurs sources exactes. `third-party.mjs collect` les télécharge, `pack` les vérifie et les réunit. [SOURCES.md](../SOURCES.md) sort du même outil. Les paquets MSYS2 viennent avec leur PKGBUILD et leurs correctifs ; la version vient de la base locale de MSYS2, celle qui a fourni les DLL.
3. **Un composant change** : comparer `inventaire.json` à la liste, corriger celle-ci, puis relancer `collect`. Une archive déjà connue dont l’empreinte change arrête l’outil. Git doit être dans le PATH : une des sources ne se télécharge que par lui. Quand jellyfin-ffmpeg change, relancer aussi `ffmpeg-notices.mjs`, qui réunit les avis des bibliothèques liées dans `licences/ffmpeg-tiers.txt`.
4. **Ce qui n’est pas livré** : les modèles de reconnaissance, qu’Immich télécharge à la demande et dont celui des visages est réservé à la recherche non commerciale ; les DLL de Microsoft, sauf celles que Python, NumPy et .NET distribuent eux-mêmes. La reconnaissance demande donc Visual C++ (x64) : s’il manque, l’accueil du panneau propose de le télécharger.
5. **FUTO Backups est retiré** par [le correctif 31](../server/patches/31-no-futo-backups.patch). Sa licence, Source First 1.1, limitait la diffusion de l’ensemble. Vérifier à chaque nouvelle version d’Immich qu’il ne revient pas par une autre dépendance.
6. **Le nom et le logo** appartiennent au projet Immich. Ce programme ne se présente jamais comme officiel.

## Validation d’une version

Après l’assemblage, copier le dossier complet sur NTFS sous un chemin contenant des espaces et des accents. Avec le Node de construction, lancer par exemple `node installer/warm.mjs "C:\travail\Été test" C:\travail\verification verify`. La commande exige un dossier de données inexistant, relève dans le diagnostic Node les entrées de cache V8 acceptées et rejetées, puis démarre la copie pour vérifier la pile. L’acceptation du cache et la réussite du démarrage sont deux contrôles distincts.

Le banc d’installation vérifie d’abord l’absence du profil d’essai, sous ses deux noms, dans le menu Démarrer, le démarrage automatique et les inscriptions de désinstallation. Son mode de capture utilise un bureau privé avec une version spécifique de l’assistant de test. Celle-ci pose les fichiers et le manifeste sous le dossier de travail, sans inscription au registre, sans raccourci et sans lancer le serveur. Les paramètres `/DStyle=light` et `/DStyle=dark` sont réservés aux deux constructions de capture. Le produit conserve le thème dynamique. Prévoir suffisamment d’espace pour les deux copies et les exécutables de test, ou demander `-SkipCaptures` si les pages ont déjà été contrôlées.

L’empreinte de l’hôte doit correspondre au binaire exact retenu. Après toute modification du lanceur ou des scripts serveur, reprendre le gel et le préchauffage. La version installable exige un hôte qui prend en charge `quit --data` et `cleanup --data`. Ne pas redistribuer un paquet non validé.

### Panneau autonome

Avec `-Panel`, l’assembleur exige ImmichWindowsEditionPanel.exe et son fichier de dépendances. Il cherche les deux paquets win-x64 du runtime sous le dossier indiqué par `-Nuget`, par défaut C:\iwe\nuget. Les versions viennent de ImmichWindowsEditionPanel.deps.json. Le gel inclut le SHA-256 des paquets NuGet de .NET et de Windows Desktop ainsi que les textes de licence et les notices fournis avec ces paquets. L’inventaire contient séparément l’empreinte des fichiers publiés du panneau.

## Préparer une mise à jour

L’outil `publish.mjs` écrit uniquement dans un dossier NTFS local de confiance. Il ne communique avec aucun service. Utiliser le Node de construction, hors du dossier de sortie. Séparer la clé, la sortie, le dépôt et les notes. Ne jamais déposer une clé dans le dossier publié.

Créer la clé **une seule fois**, sur le poste de signature, et conserver une sauvegarde privée protégée. La seule sortie standard de cette commande est la clé publique SPKI en base64, à intégrer au panneau avant sa construction.

```powershell
node installer/publish.mjs --new-key C:\secrets\editeur.pem
```

Le fichier PEM PKCS#8 est créé sous une ACL Windows réservée à l’utilisateur, sans remplacement possible. Une clé de remplacement nécessiterait de mettre à jour les panneaux qui font confiance à l’ancienne. La commande suivante lit le chemin de la clé depuis l’environnement de cette session. Les notes sont un texte court en français, UTF-8, limité à 8 Kio. Exécuter uniquement sur l’installateur final vérifié, après une éventuelle signature Authenticode.

```powershell
$env:IWE_KEY = 'C:\secrets\editeur.pem'
node installer/publish.mjs C:\livraison\Immich-Windows-Edition-4.0.1.4-x64.exe C:\diffusion C:\livraison\notes.txt
Remove-Item Env:\IWE_KEY
```

L’éditeur copie l’EXE dans un dossier temporaire du volume cible, mesure sa taille et son SHA-256, puis signe les octets UTF-8 exacts de `latest.json`, saut de ligne final inclus. La signature ECDSA P-256 avec SHA-256 est stockée dans `latest.json.sig` sous forme de 64 octets IEEE P1363. Un numéro de version déjà présent ne peut pas être réutilisé pour une autre image. Le verrou `.iwe-publication` empêche deux éditeurs de travailler simultanément.

L’EXE devient accessible en premier, suivi de la signature et du manifeste. Chaque nom apparaît de façon atomique. Le remplacement des deux derniers fichiers est distinct. Pendant l’intervalle ou après une coupure, le panneau peut refuser la paire. Reprendre alors la même publication, après avoir vérifié l’absence d’éditeur en cours si un verrou orphelin doit être retiré. Pour servir le résultat, conserver ces trois fichiers ensemble et sans transformation, en particulier sans conversion des fins de ligne. La signature du manifeste ne remplace ni Authenticode ni les obligations de redistribution.

Le contrôle `node installer/test-publish.mjs C:\travail C:\livraison\installeur-de-test.exe` crée une clé jetable puis supprime les fichiers temporaires. Il vérifie la clé publique, la signature, les octets de l’EXE, le refus d’écraser une clé et le refus de réutiliser une version avec des octets différents.

La mise à jour depuis le panneau exécute `/SILENT /SP- /NORESTART`. L’assistant reprend la langue et le chemin déjà enregistrés. Pour un programme existant, ce mode conserve le réglage de démarrage effectif, même s’il a changé dans le panneau. Le banc utilise un bureau privé pour contrôler les messages de refus d’une régression de version. Les options `/VERYSILENT /SUPPRESSMSGBOXES` sont réservées aux essais sans interaction.

## Archive de l’édition Windows

Pour construire la version destinée à l’installation, partir du commit exact de construction et transmettre son SHA complet avec `-SourceCommit`. Sans ce paramètre, la construction finale retient le HEAD courant avant assemblage et le contrôle de nouveau avant et après l’archivage. Le gel des binaires, le mode `-StageOnly` et le mode `-TrialBuild` n’ajoutent pas l’archive automatiquement. Pour préparer un dossier complet avant compilation Inno, associer `-StageOnly` et `-SourceCommit`. Le chemin du Git de construction se règle par `-Git`.

`sources.mjs` vérifie la révision, l’absence de modifications et de fichiers non suivis dans le périmètre, les types de fichiers et plusieurs signatures de données privées. Il utilise `git archive --format=zip` pour les seuls dossiers `server`, `ml`, `host`, `panel`, `installer`, `tests/hote` et `docs/guide`. Les autres documents de travail restent privés. Un fichier virtuel `LISEZ-MOI.txt` donne la révision de construction et le tag [Immich v4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a). Le script vérifie le commentaire de révision de l’archive et compare les deux copies après écriture dans `licences` et `versions/<version>/build/www`. L’archive est créée après le contrôle des entrées afin de ne pas faire dépendre le SHA du commit d’un fichier qui contient ce SHA.

Quand l’archive est présente, le préchauffage la télécharge sans session sur le port local et compare chaque octet aux deux copies. Il ouvre ensuite un compte d’essai dans les données temporaires et vérifie le lien dans `/api/server/about`. Les données de cette instance ne doivent pas être conservées dans le paquet. Ce contrôle ne garantit pas la visibilité du lien pour les invités d’un album.

Le contrôle automatisé ne suffit pas à autoriser une diffusion. Avant de mettre en ligne, lire le contenu effectivement extrait, confirmer que les exécutables proviennent du commit annoncé, contrôler l’offre complète de sources et faire un vrai téléchargement sans session de `/immich-windows-edition-sources.zip`. L’archive contient les adaptations et les recettes de construction. Elle ne contient pas l’arbre intégral d’Immich ni les sources de toutes les dépendances. Les vérifications de redistribution décrites plus haut restent nécessaires.

## Panneau et mode d’emploi

Quand un panneau accompagne la nouvelle version, l’assistant vérifie l’ancien dossier et refuse un lien, une jonction ou un dossier préexistant sans manifeste d’installation. Il ferme le panneau de cette installation, reconnu à son chemin, puis demande la fermeture par `ImmichWindowsEdition.exe quit` avant de retirer l’ancien répertoire `panel`. L’ordre compte : jusqu’à la 4.0.1.4, une fenêtre ouverte pouvait retenir le serveur, qui n’entendait plus `quit`. Ainsi, les DLL retirées du nouveau runtime ne persistent pas. Une interruption après cette suppression peut nécessiter la réparation de l’interface. Les arborescences de versions du serveur restent distinctes.

`assemble.mjs` intègre le guide dès que son index est présent ou que le panneau est demandé. L’ensemble est figé dans `versions.json`. Le fichier `guide.mjs` limite la liste à aux deux pages, en français et en anglais, à leur style et à leurs seize captures. Conserver uniquement des illustrations sur données de démonstration et les contrôler visuellement. Le guide de l’installation est copié dans `{app}\guide` et remplacé selon les mêmes règles que le panneau. Le contrôle des sources applique aussi cette liste au contenu de l’archive publique.
