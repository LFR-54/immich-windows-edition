# Immich Windows Edition · couche Windows du serveur Immich 4.0.1

## Construire

Le contrôle `tools/check-encoding.mjs` examine les correctifs avant application et les fichiers texte du site recompilé avant assemblage. Il vérifie l’UTF-8 strict, signale les suites d’encodage suspectes et compare les décompressions gzip et Brotli au fichier livré. Les occurrences légitimes des mots « Âge » et « VERSÃO » sont conservées dans les traductions.

Dans un processus PowerShell neuf, depuis ce dossier. Le répertoire de travail court et les deux sous-dossiers de sortie doivent être absents.

```powershell
powershell.exe -NoProfile -File .\build.ps1 -Work C:\iwe\astra\s-new -Output C:\iwe\astra\version
powershell.exe -NoProfile -File .\test.ps1 -Work C:\iwe\astra\s-new -Mode Windows
```

- Les valeurs par défaut de [build.ps1](build.ps1) correspondent aux artefacts locaux de la phase d’étude. Fournir l’arbre GitHub [4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a) non modifié, Node 26.15.1 x64 et Git portable sous `Tools`, pnpm 12.26.0 sous `Cache\pnpm\pnpm-native.exe`. `Cache\st` et `Cache\cache` contiennent les paquets et métadonnées. Construction hors ligne par défaut. `-Online` autorise pnpm à compléter le cache selon le verrou ; il le faut quand un correctif change `pnpm-lock.yaml`, car pnpm vérifie alors en ligne l’âge et l’origine des paquets.
- `Modules` fournit les sorties locales `native` et `walkrs`, DLL comprises. `Resources` fournit les fichiers géographiques et le plugin WASM répertoriés dans [resources.json](tools/resources.json). Ce fichier donne leurs empreintes. Le script vérifie les entrées du tag, les outils Node/pnpm et les ressources, puis chaque correctif. Les deux modules se construisent avec [native/build.ps1](native/build.ps1) et [walkrs/build.ps1](walkrs/build.ps1).
- `server` et `build` se déplacent ensemble. Le premier contient déjà les deux modules natifs et les dépendances de production. `test.ps1` distingue `Upstream`, `Paths` avec adaptation des imports TypeScript et outils Unix de test, et `Windows` avec en plus deux fichiers de tests ajustés aux lettres de lecteur. Les originaux des tests sont restaurés en fin de passe. Conserver les rapports JSON hors distribution, leurs diagnostics peuvent contenir l’environnement de test.

### FUTO Backups

Immich 4.0.1 contient un module de sauvegarde, FUTO Backups. Il demande restic, absent de cette édition, et sa licence, Source First 1.1, réserve sa diffusion au non commercial. [Le correctif 31](patches/31-no-futo-backups.patch) le retire du serveur, du site et de `pnpm-lock.yaml`, avec les dépendances qu’il était seul à demander. Les sauvegardes de la base par Immich restent.

### Regroupement du serveur

Après la compilation, [bundle.mjs](tools/bundle.mjs) travaille sur l’installation de production privée et utilise esbuild 0.28.2 verrouillé par Immich. Les tests Vitest portent sur les sources séparées. La livraison contient des modules ESM partagés, sans minification des noms. Les classes Nest, les journaux et les références aux classes gardent leurs noms. Les redirections Windows sont choisies en fonction du fichier importateur. Pour `fluent-ffmpeg`, seul le processeur qui lance les conversions reçoit notre adaptateur de processus. Le [préchargement](windows/preload.mjs) fournit encore les chemins d’origine pour retrouver les données et le mode intégré. Il n’installe plus de crochet de résolution.

La [liste des modules relus](tools/bundle-locations.json) fixe les empreintes des fichiers qui utilisent leur emplacement et du fournisseur de migrations. Lors d’une mise à jour, relire chaque changement, notamment les accès au système de fichiers, les imports dynamiques et les dossiers de données. Le regroupement échoue pour une nouvelle dépendance introuvable hors optionnels connus, un emplacement inattendu ou un fournisseur de migrations modifié. Kysely conserve son contrôle des modules de migration. La lecture du dossier et les imports passent par une table générée.

[pack.mjs](tools/pack.mjs) conserve les binaires et leurs dépendances déclarées, ainsi que les données de Socket.IO, gRPC et les préréglages de FFmpeg. Les outils de construction, les cartes de sources et Prettier restent hors de la livraison. Les modèles HTML et texte utilisent effectivement ReactDOM et les deux versions de Tailwind. Les chemins de la ligne de commande Fig et le formatage facultatif `pretty` sont exclus. [Les contrôles après assemblage](tools/optional-smoke.mjs) exercent le rendu de ces courriels sans envoi, une découverte OAuth sur la boucle locale, et les ressources Swagger.

[Les notices](tools/bundle-notices.mjs) associent aux modules intégrés les fichiers de licence, les mentions du code et les avis présents dans les README. Les compléments de [licenses](tools/licenses) donnent leur URL source. Pour `@oazapfts/runtime` et `truncate-utf8-bytes`, les paquets indiquent la licence sans en livrer le texte. Les avis incluent le texte standard SPDX correspondant et signalent sa provenance. Les intégrations restent à examiner lors de toute redistribution.

### Reconstruire le noyau natif Windows

Exécuter [native/build.ps1](native/build.ps1) dans un nouveau PowerShell. Le script travaille sur une copie de `native/` du tag officiel. Il exige un dossier de sortie neuf et le cache Cargo du verrou en mode hors ligne. `-Online` autorise les téléchargements manquants sous verrou. Prévoir MinGit, MSYS2 CLANG64, Rust GNU, LLVM, pkg-config et libvips 8.19 avec ses modules HEIF et JXL, tous pour x64 UCRT. L’option `-Target` réutilise un cache Cargo de confiance. Veiller à conserver le même environnement MSYS2 que pour le paquet validé.

```powershell
powershell.exe -NoProfile -File .\native\build.ps1 -Work C:\iwe\astra\rust-new -Output C:\iwe\astra\modules\native
```

### Reconstruire walkrs

[walkrs](https://github.com/immich-app/walkrs) 0.0.17 parcourt les dossiers des bibliothèques. [Le correctif](walkrs/windows-paths.patch) accepte les lettres de lecteur et les partages réseau, et rend les chemins avec des barres obliques. [Cargo.lock](walkrs/Cargo.lock) fixe ses dépendances, que le projet d’origine ne verrouille pas. La recette lance ses essais avant de livrer le module.

```powershell
powershell.exe -NoProfile -File .\walkrs\build.ps1 -Source C:\iwe\src\walkrs -Work C:\iwe\astra\walkrs-new -Output C:\iwe\astra\modules\walkrs
```

Placer `walkrs` à côté du nouveau `native` et fournir `-Modules C:\iwe\astra\modules` au script de construction du serveur. Le script natif résout les DLL CLANG64 à partir des importations PE. Le fichier d’import vide pour napi-build reste dans le dossier de travail. Le module résout les symboles Node dynamiquement.

## Préparer le cluster privé

PostgreSQL 19, UTF-8, ICU `und`, authentification SCRAM, boucle locale et port privé. Installer les fichiers d’extension pgvector dans ce PostgreSQL. À la création et à chaque changement de version, avant tout démarrage applicatif, ouvrir la base `postgres` avec son administrateur, transmettre `VITRINE_DATABASE_PASSWORD` au seul processus psql et exécuter `psql.exe -X -v ON_ERROR_STOP=1 -f <version>\server\bootstrap.sql`. Le [SQL](bootstrap.sql) est rejouable et renouvelle le secret du rôle. Ne pas activer l’écho des requêtes. Le serveur requiert le propriétaire dédié non superutilisateur. La restauration remplace les objets de ce rôle dans cette base. Ne jamais partager ce rôle avec un autre service. Accepter uniquement des dumps de confiance issus de cette distribution.

## Lancer

Depuis `<version>\server`, avec un environnement filtré, sans variables héritées Node, PostgreSQL, Immich ou Redis. Démarrer PostgreSQL et Valkey, puis l’API. Attendre son événement `ready` et lancer le second rôle uniquement hors maintenance.

```text
node.exe --import ./windows/preload.mjs ./windows/launch.mjs api
node.exe --import ./windows/preload.mjs ./windows/launch.mjs microservices
```

| Variables à fournir pour les deux rôles | Valeur |
|---|---|
| `IMMICH_PORT` | Port de l’API entre 1 et 65535 |
| `IMMICH_MEDIA_LOCATION` | Dossier persistant absolu sur lecteur local, forme `C:/…` |
| `DB_USERNAME`, `DB_DATABASE_NAME`, `DB_PASSWORD`, `DB_PORT` | `vitrine`, `immich`, secret du rôle et port local |
| `REDIS_PASSWORD`, `REDIS_PORT` | Secret et port local Valkey, politique noeviction |
| `PG_BIN` | Dossier absolu contenant pg_dump.exe et psql.exe |
| `FFMPEG_PATH`, `FFPROBE_PATH` | Chemins absolus des deux exécutables privés |
| `SystemRoot`, `TEMP`, `TMP`, `PATH` | Conserver le contexte Windows du compte et limiter le chemin aux dossiers de Node, FFmpeg et Windows |

| Variables facultatives | Comportement |
|---|---|
| `IMMICH_HOST`, `IMMICH_TRUSTED_PROXIES` | API sur 127.0.0.1 par défaut, proxy 127.0.0.1. Rester local jusqu’à création de l’administrateur. |
| `VITRINE_NEAR` | L’hôte la fournit au rôle API, y compris en maintenance. Liste de sous-réseaux IPv4 séparés par des virgules, parmi `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` et `100.64.0.0/10`. Autorise aussi la source exacte `127.0.0.1`. Une valeur vide, invalide ou dupliquée interrompt le lancement. Absente, aucun filtrage ajouté. |
| `IMMICH_ALLOW_SETUP` | `true` au premier démarrage local uniquement |
| `IMMICH_BUILD_DATA` | Par défaut le dossier frère `build` |
| `IMMICH_CONFIG_FILE` | Chemin absolu. L’omettre pour laisser tous les réglages administrables. |
| `VITRINE_LOCAL_DRIVES` | Lettres physiques distinctes en majuscules, sans espace ni séparateur, par exemple `AC`. Même valeur pour les deux rôles. Absente, aucun profil distant. Vide ou mal formée, lancement refusé. |
| `VITRINE_ML` | `1` autorise l’IA selon le réglage Immich, activé par défaut. Les autres valeurs la verrouillent à faux sans modifier le choix en base. Au premier démarrage ou changement de configuration qui active une fonction, le worker enfile les tâches manquantes correspondantes et le consigne dans `system_metadata`. |
| `IMMICH_MACHINE_LEARNING_URL` | Obligatoire si `VITRINE_ML=1`. URL HTTP du relais sur `127.0.0.1` avec port explicite. Le lanceur la convertit en tableau `IMMICH_CONFIG_MACHINE_LEARNING_URLS`. |
| `VITRINE_PUBLIC_URL` | Origine HTTP(S) de partage sans identifiants. Sert quand `server.externalDomain` est vide. Un changement d’adresse dans le panneau prend effet au redémarrage des deux rôles. |
| `PGIDLE_TIMEOUT` | 10 secondes par défaut |
| `NODE_OPTIONS`, `VIPS_CONCURRENCY`, `UV_THREADPOOL_SIZE`, `OMP_NUM_THREADS`, `RAYON_NUM_THREADS` | Profil mesuré `--max-old-space-size=640 --v8-pool-size=2`, `1`, `2`, `1` et `2` |

Le lanceur force la production, pgvector, les hôtes locaux de PostgreSQL, Valkey et des microservices, le rôle et `NO_COLOR=1`. Les URL de connexion composites et sockets Redis sont refusées. `VITRINE_EMBEDDED` est interne.

## Contrôle

Conserver stdin ouvert. Une ligne JSON UTF-8 par ordre, `{"op":"stop"}`, `{"op":"status"}`, `{"op":"pause","reason":"memory"}` ou `{"op":"resume"}`. La pause locale des 16 files du worker suspend aussi les FFmpeg hors HLS. Les autres tâches en cours se terminent. Les limites HLS restent pilotées par Immich. Notifications, sauvegarde et tâches de fond restent ouvertes.

Quand une conversion hors HLS est encore active trois secondes après `stop`, le worker coupe ces FFmpeg et sort sans valider le travail en cours. BullMQ récupère les travaux abandonnés après expiration des verrous et détection de blocage. Conserver Valkey et son journal AOF. Les conversions interrompues recommencent depuis le début. Tester la séparation HLS avec `node tools/test-children.mjs microservices`, `FFMPEG_PATH` et un `TEMP` de test.

Lire stdout et stderr en continu. Seules les lignes stdout commençant par `@vitrine ` portent du JSON. Chaque événement inclut `event` et `role`. `ready` fournit `port` et `maintenance`, `maintenance` donne `active:true` et `url`, `queues` donne `ready`, `paused`, `names` et, sur le worker, les totaux `active`, `waiting`, `prioritized`, `delayed`, `failed`, `suspend` et `resume` donnent le `pid`. Vérifier l’appartenance au Job et l’image FFmpeg avant d’agir sur un PID.

L’URL de maintenance contient un jeton de quatre heures. Le lanceur publie une nouvelle URL toutes les trois heures. Filtrer la ligne entière avant la journalisation. La garder uniquement en mémoire pendant la maintenance et vérifier l’origine `http://127.0.0.1:<port>` avant ouverture.

Arrêter microservices, API, Valkey et PostgreSQL dans cet ordre. EOF équivaut à stop. Codes 0 pour arrêt demandé, 7 pour redémarrage Immich, 75 pour un worker écarté pendant maintenance, autres pour erreur. La sonde de restauration lance une API temporaire sur un port éphémère de boucle locale.

`opening` précède l’ouverture des connexions. Avant lui, le rôle charge son code sans pouvoir lire ses ordres. Il n’a encore rien à refermer et l’hôte peut le terminer sans attendre. Ensuite et jusqu’à `ready`, `stop` interrompt l’amorçage sauf entre l’acquisition et la libération du verrou de migration. Suspendre l’échéance d’arrêt à la réception de `migration` avec `active:true`, puis la rétablir à `active:false`. Le worker publie `queues` si les compteurs ont changé en cinq secondes, ainsi que sur `status`. `waiting` inclut déjà `prioritized`.

## Récupération du compte administrateur

Seul le superviseur local doit envoyer cet ordre, sur l’entrée standard privée de l’API en marche normale. Ne pas l’exposer sur le réseau, dans les arguments d’un processus, dans une variable d’environnement ou dans un journal. Tout composant qui peut écrire dans cette entrée dispose de droits administratifs sur la photothèque.

- L’entrée est une ligne JSON `{"op":"password","password":"<valeur saisie>","disconnect":false}`. La chaîne doit avoir une longueur JavaScript d’au moins huit unités UTF-16, comme le contrôle `newPassword` de l’API Immich. Seule la valeur booléenne `true` demande la révocation de toutes les sessions de cet administrateur.
- Le succès donne `@vitrine {"event":"password","role":"api","email":"<adresse du compte>","login":true}`. `CliService.resetAdminPassword` choisit le compte selon la règle de la commande d’origine. S’il en existe plusieurs, `UserRepository.getAdmin` n’impose aucun ordre. Afficher l’adresse renvoyée et éviter de la journaliser.
- Quand la connexion par mot de passe était coupée, l’API appelle `enablePasswordLogin()` puis relit la configuration sans cache. La valeur `login:false` indique que le mot de passe a été changé et que l’option reste désactivée, par exemple si `IMMICH_CONFIG_FILE` la verrouille. Corriger alors la configuration qui impose cette valeur. `login:true` confirme l’option active, sans tester le mot de passe par une connexion supplémentaire.
- L’échec donne un seul code dans `@vitrine {"event":"password","role":"api","error":"invalid"}`. Les codes sont `invalid` pour une valeur absente, mal typée ou trop courte, `not-ready` durant le démarrage, la maintenance ou la fermeture, `no-admin` sans compte administrateur, `failed` pour une autre erreur. Les écritures d’Immich sont successives. Après `failed`, vérifier l’état avant de répéter l’opération. Le processus de traitement ignore cet ordre.
- Les commandes acceptées empruntent la même file séquentielle que les bibliothèques. La fermeture attend la fin des commandes déjà acceptées. L’événement ne contient jamais le mot de passe renvoyé en interne par le service de CLI.

`tools/test-password.mjs` s’exécute avec le Node fourni, depuis le dossier serveur assemblé. Utiliser uniquement un cluster PostgreSQL initialisé pour cet essai, Valkey vide, des ports privés de boucle locale, les variables normales de l’API et un nouveau dossier média. L’activation explicite `VITRINE_TEST_EMPTY_PASSWORD_DB=1` est nécessaire. Le banc crée un compte jetable et laisse sa base en maintenance. Il vérifie les sessions par HTTP, l’option de connexion verrouillée et les sorties des processus. Aucun vrai identifiant à fournir.

## Bibliothèques sur lecteurs montés

Dans l’administration Immich, créer une bibliothèque externe et ajouter le chemin absolu, par exemple `R:\Photos`. Le compte Windows qui exécute le programme doit voir ce lecteur. Son montage et son cache sont gérés séparément par le logiciel choisi par l’utilisateur, par exemple RaiDrive. Le programme ne reçoit pas les identifiants du fournisseur. Conserver la même affectation des lettres. Si une lettre est réaffectée à un autre compte contenant des noms identiques, la lettre et le chemin ne suffisent pas à reconnaître un changement d’original.

L’hôte fournit la liste des disques physiques à chaque processus. Un lecteur qui apparaît après le démarrage reste donc couvert par le profil distant. Pour les racines distantes validées, l’API conserve la lettre majuscule et l’orthographe déjà enregistrée quand seule la casse change. Elle évite `realpath`, qui pourrait remplacer le chemin par un nom UNC. Les dossiers locaux conservent la résolution physique.

Une racine inaccessible ou un parcours incomplet interrompt la réconciliation des fichiers manquants de toute bibliothèque externe. Pour une racine distante connue, une énumération sans aucun média reconnu interrompt également cette opération, même si d’autres racines de la bibliothèque sont bien remplies. Les notifications de suppression du lecteur distant attendent une analyse complète. Une déconnexion qui ne masque qu’une partie des fichiers, sans erreur signalée par le fournisseur, ne peut pas toujours être distinguée d’une vraie suppression. En cas de vidage voulu de toute une racine, la retirer de la bibliothèque. Les erreurs temporaires sont différées dans BullMQ à partir de 30 secondes, avec une variation aléatoire et un délai croissant, dans la limite de 32 tentatives.

Pour un RAW distant, le serveur cherche d’abord un aperçu intégré. À défaut, le décodeur développe le RAW complet. Une image illisible sur une copie complète échoue comme un média endommagé. Les échecs de lecture du lecteur peuvent être différés.

Pour un MP4 ou MOV distant, le correctif [15](patches/15-remote.patch) lit les en-têtes et les tables, saute les charges de remplissage `free` et `skip` reconnues et prend assez de données pour conserver la première image vidéo complète. Il s’appuie sur les tables de positions `stco` ou `co64` et les tailles `stsz`. Les décalages restent valables dans la copie locale, où les intervalles sautés valent zéro. Un index situé après les données est recollé au `mdat` raccourci. Les appels d’extraction et de décodage vidéo utilisent cette copie. Les autres formats utilisent au plus 2 Mio du début du fichier.

Les plafonds par préparation sont de 24 Mio lus sur le fichier vidéo, 512 en-têtes et 32 Mio de taille locale. Les préparations vidéo sont sérialisées et se partagent 32 Mio de fichiers temporaires avec les photos mises en cache. Un dépassement de budget peut empêcher la génération de l’aperçu. Les lectures anticipées et le cache du fournisseur, les accès natifs aux RAW, le visionnage demandé par l’utilisateur et les aperçus persistants d’Immich ont leurs propres coûts.

Le correctif [20](patches/20-remote-hls.patch) traite jusqu’à 432 000 images, y compris les vidéos tout-intra sans table `stss` (deux heures à 60 images/s). Cette limite concerne le nombre d’images, sous réserve que la copie tienne dans les deux budgets. Les index fragmentés, chiffrés ou avec des montages complexes ne donnent pas d’index HLS distant. Les [tests de copie et d’index](tools/remote-samples.mjs) s’exécutent à chaque construction.

La conversion vidéo de fond et l’extraction vidéo des photos animées sont écartées pour les fichiers distants. La diffusion HLS à la demande est activée par défaut pour toutes les installations de cette édition, vidéos locales comprises. Les valeurs explicites en base, dans un fichier ou dans l’environnement restent prioritaires. Une désactivation par l’administrateur est enregistrée. Les vidéos sans index exploitable peuvent nécessiter un lecteur capable de décoder l’original. Pour les aperçus PNG issus d’une vidéo, chaque étape (décodage, filtre et encodage) utilise un seul fil pour limiter le nombre de grandes images retenues simultanément. Le décodeur HLS dispose de la moitié des processeurs logiques accessibles, arrondie vers le bas et bornée entre un et quatre fils. Le temps réel dépend du débit du lecteur, du processeur disponible et du codec. Sur la machine d’essai, une vidéo ProRes HQ de 5 776 × 3 056 dépasse les capacités de conversion en temps réel à quatre fils.

Les travaux distants identifiables reçoivent la priorité BullMQ 100. Les envois locaux passent devant le travail distant en attente. Les modifications de date, description, note et étiquettes restent en base, sans écrire de XMP. Une suppression définitive dans Immich laisse l’original distant en place et ajoute une exclusion littérale à la bibliothèque. Supprimer ce motif dans Immich puis relancer l’analyse pour réimporter le fichier. La nouvelle fiche ne récupère pas les anciennes modifications.

## Lecture et reprise après restauration

Le lecteur web essaie d’abord la lecture authentifiée habituelle, y compris pour un lien partagé. Une erreur de décodage ou le choix de la qualité automatique demande le HLS si le serveur le propose. Ce réglage est global, y compris pour les vidéos locales. Une conversion déjà disponible peut servir directement. La politique de conversion de fond reste indépendante. Le client mobile est inchangé.

Le worker publie `@vitrine {"event":"playback","role":"microservices","active":true,"sessions":1}` au premier FFmpeg HLS, puis le nombre de sessions actives à chaque variation. La fermeture ou l’abandon de la dernière donne `active:false` avec `sessions:0`. Après disparition du client, compter cinq à six minutes sans activité. Une pause de l’indexation laisse le HLS avancer, sous réserve de sa propre régulation de lecture.

L’API déplace les références de la racine média en une transaction avant `ready`. La première valeur valide initialise `system_metadata`. Aucun chemin sur lecteur externe n’est remappé automatiquement.

Après remise à zéro de la file privée, envoyer une fois `{"op":"requeue-missing"}` au worker prêt. Il réutilise les sélecteurs Immich avec `force:false`. La réponse `@vitrine {"event":"requeued","role":"microservices","counts":{"AssetGenerateThumbnails":1},"total":1,"unresolvedMoves":0}` compte les soumissions par nom de tâche. En cas d’erreur, `error` vaut `busy`, `not-ready` ou `queue-failed`. Ne pas répéter sur une file déjà alimentée. Une ligne `asset_file` existante dont le fichier a disparu relève du contrôle d’intégrité séparé. Les déplacements sans cible exploitable ou avec modèle de stockage désactivé restent signalés par `unresolvedMoves`.

Le lecteur détecte également un MP4 dont le navigateur ne sait lire que le son. Au moment où la lecture devient possible, une largeur vidéo nulle déclenche la diffusion adaptative si elle est permise. Les événements du menu sont capturés avant que media-chrome n’arrête leur propagation.

### Contrôle réseau et arrêt pendant le premier lancement

Le filtre porte sur **l’adresse du pair TCP**. Un proxy écoutant sur ce poste paraît local au serveur. Il faut configurer séparément la publication, l’authentification et les limites du proxy. Le filtre ne fait aucune confiance supplémentaire aux en-têtes HTTP. Sur Node 26.15.1, [l’événement de démarrage d’écoute](https://nodejs.org/api/diagnostics_channel.html#event-tracingnetserverlistenasyncstart) permet de poser une [BlockList](https://nodejs.org/api/net.html#class-netblocklist) avant l’acceptation. Le contrôle utilise le comportement de la version précise de Node. Rejouer ces tests avant un changement de runtime.

- `node server/tools/test-near.mjs` vérifie en boucle locale les adresses source, les requêtes HTTP et les demandes de passage en WebSocket, y compris le compteur d’événements de connexion et une règle préexistante.
- `node server/tools/test-near-maintenance.mjs <programme> <données-neuves>` ouvre deux connexions réelles avec chaque source pour l’API et son remplacement en maintenance. Le dossier jetable est laissé en maintenance.
- `node server/tools/test-stop-startup.mjs <programme> <données-neuves>` demande l’arrêt dès le début de l’import des villes, puis vérifie la reprise intégrale de l’import de cette version. Pendant le démarrage, le lanceur laisse Nest restituer l’application pour fermer les connexions SQL. Un délai de quinze secondes hors migration borne cette attente. Le correctif 28 abandonne un import géographique interrompu à la frontière d’un lot et empêche de marquer comme à jour une table incomplète.

### Conversion interrompue, publication et reprise

Le correctif 30 traite le cas où FFmpeg termine avec le code 0 après avoir perdu une partie de la vidéo par manque de ressources. Il consulte le flux d’erreurs des aperçus et de chaque passe, y compris les lignes antérieures au tampon final de la bibliothèque. Les chemins et les métadonnées sont écartés. Une erreur de décodage de paquet isolée reste tolérée. Un manque de mémoire, un disque plein ou une erreur d’entrée-sortie empêchent la publication. Le repli matériel vers le logiciel reste celui d’Immich. Si le traitement logiciel rencontre aussi une pénurie, le travail BullMQ repart après deux minutes, avec au plus trois démarrages au total. Un échec persistant apparaît dans la file. Après libération des ressources, demander une nouvelle conversion.

Le fichier de travail voisin porte le suffixe `.mp4.partiel`, avec un conteneur MP4 demandé explicitement. Les deux passes partagent le même préfixe pour leurs journaux. Les journaux, leur fichier `.mbtree` et le résultat en échec sont nettoyés. Une interruption brutale peut laisser ce voisin, qui sera réutilisé à la prochaine conversion. Le contrôle d’intégrité filtre les extensions multimédias dans `StorageRepository.walk`. La publication essaie le renommage direct. Si Windows le refuse, elle déplace la version lue vers `.mp4.ancien`, publie le nouveau fichier et demande la suppression de l’ancien. Cette opération laisse au lecteur déjà ouvert son ancien contenu. Si le second renommage échoue, elle restaure l’ancien nom avant de réessayer. Ces deux changements de nom sont distincts et une ouverture entre les deux peut ne rien trouver. Si le processus s’arrête à cet instant, la conversion suivante remet le fichier précédent en place avant de reprendre le travail. Les refus temporaires de Windows donnent lieu à vingt nouvelles tentatives espacées de 500 ms. Une erreur de permission à la lecture de la source ne déclenche pas ce mécanisme. Après publication, une différence de durée supérieure à 5 % produit un avertissement. Cette vérification ne prouve pas l’intégrité du contenu.

### Partage par lien dans Immich 4.0.1

Copier l’adresse de l’album `/share/<clé>` telle que fournie par Immich. Lors des essais, elle renvoie HTTP 200 et le clic sur une vignette ouvre le média. Si l’on charge directement `/share/<clé>/photos/<identifiant>` ou si l’on ajoute une requête comme `?q=1`, le serveur renvoie la page HTML avec HTTP 404. Le navigateur a pu afficher le média mais un robot peut refuser la page et les balises d’aperçu du partage manquent. Dans `server/src/services/api.service.ts`, la version amont traite tout le suffixe de `request.url` comme la clé. Cette route est inchangée ici.

Un lien protégé provoque d’abord une réponse HTTP 401 de `/api/shared-links/me`. Le client amont attend `Password required` pour afficher le formulaire (`web/src/lib/utils/shared-links.ts`). Une fois le mot de passe accepté, contrôler que l’album est effectivement visible.
