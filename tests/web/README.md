# Parcours Edge

Le banc ouvre Microsoft Edge sans fenêtre avec un profil neuf sous le dossier de travail. La connexion DevTools utilise le WebSocket de Node. Les paramètres du serveur sont écrits avant son démarrage et les ports sont choisis sur la boucle locale. Il faut un programme assemblé, Node 26, le corpus Immich de test, une vidéo HEVC de test et un dossier neuf sur NTFS.

```powershell
node .\tests\web\parcours.mjs C:\travail\Programme C:\travail\web-1 C:\corpus\test-assets C:\corpus\4k-hevc.mp4
```

Le mode courant utilise une bibliothèque externe locale avec des copies des six fichiers. Le banc désactive la conversion persistante et active la diffusion à la demande dans sa propre instance. On peut indiquer le chemin de `msedge.exe` en dernier argument. Aucune installation de pilote dans ces scripts.

Pour le profil distant, fournir le chemin absolu de Python 3 dans `VITRINE_TEST_PYTHON` et ajouter `--remote`. Le banc associe la lettre libre `R:` au sous-dossier temporaire `subst-vitrine` après démarrage des rôles et la libère à la fin. Il refuse de remplacer une lettre existante. Il utilise un vrai dossier local pour tester les décisions du serveur, sans reproduire les caches ni les délais d’un fournisseur.

Le banc crée le compte, se connecte et envoie un JPEG depuis la page. Il attend les vignettes dans la chronologie, vérifie les dimensions des images de la visionneuse, recherche par nom, ouvre la carte et vérifie la réponse des marqueurs. Le trafic des pages est limité à la boucle locale. Le style cartographique distant est donc bloqué et sa requête est consignée. La présence du canevas et le succès de l’API ne prouvent pas le rendu du fond de carte.

Pour la vidéo, le contrôle porte sur l’élément du lecteur, la position, les dimensions décodées, les réponses HTTP et le niveau choisi. Le test H.264 vérifie l’absence de manifeste HLS. Le test HEVC accepte la lecture native si le navigateur la prend en charge. En local, l’analyse complète des paquets fournit un index et le lecteur peut utiliser HLS. L’album et le lien sont créés par l’API. Leur ouverture et la lecture utilisent un contexte distinct, sans les cookies du propriétaire.

Les résultats se trouvent dans `rapport.json` et dans les captures PNG. Inspecter les requêtes annulées, les blocages volontaires et les erreurs de console, y compris si le programme rend 0. Le rapport retire les paramètres d’URL et la clé de partage des chemins. Le profil de navigateur, les bases et les journaux contiennent des données de test sensibles. Les garder hors du dépôt.

## Le guide de mise en place

[guide.mjs](guide.mjs) suit la mise en place d'un serveur dans Edge, en français : comptes, bibliothèque externe, album partagé, lien protégé puis coupé, restauration. Il copie ensuite les photos et remonte une seconde installation à partir de cette copie. À relancer après toute modification des pages d'Immich. Le dernier argument, facultatif, reçoit trois images. Le banc crée `C:\Photos` et l'efface ; il refuse de démarrer si ce dossier existe.

```powershell
node .\tests\web\guide.mjs C:\travail\Programme C:\travail\guide-1 C:\corpus\test-assets docs\images
```

## Mesure séparée de FFmpeg

Sous Windows x64, avec Python 3.14 et `ffprobe.exe` à côté de `ffmpeg.exe`, exécuter dans un Job limité à la charge voulue.

```powershell
python -I -B .\tests\web\mesure-video.py C:\travail\ffmpeg\ffmpeg.exe C:\corpus\4k-hevc.mp4 C:\travail\mesure-1
```

Le programme relève le pic de mémoire privée engagée de chaque FFmpeg et le maximum de son ensemble résident, puis compare les empreintes des mêmes images 720p non compressées. L’écart entre paquets reçus et images sorties est un indicateur du travail en vol. Le nombre de surfaces allouées par le décodeur ne se déduit pas de cette seule valeur.

## Onze fichiers de prise de vue

Ce parcours exige des originaux autorisés sur NTFS, une copie de travail du programme, Python Windows x64 et un dossier neuf sur C:. Aucun fichier privé ne fait partie du dépôt. Le corpus comprend un DNG, quatre JPEG, trois RW2 et trois MOV. La liste triée doit suivre l’ordre de `corpus-prive.py`. La première vidéo sert aussi au test de diffusion à la volée. Ne pas substituer un dossier de photos complet au corpus de onze éléments.

```powershell
$env:VITRINE_TEST_PYTHON = 'C:\outils\python.exe'
& $env:VITRINE_TEST_PYTHON -I -B .\tests\web\corpus-prive.py copier A:\corpus-autorise C:\essai\copies
node .\tests\web\medias.mjs C:\essai\Programme C:\essai\parcours C:\essai\copies\Photos
& $env:VITRINE_TEST_PYTHON -I -B .\tests\web\corpus-prive.py verifier A:\corpus-autorise C:\essai\copies
```

Le dossier parent `C:\essai` doit déjà exister. Le premier script refuse les points de réanalyse dans les chemins du corpus, attribue des noms neutres aux copies et vérifie leur empreinte SHA-256. Exécuter le dernier contrôle même si Edge ou le programme s’arrête en erreur. Après examen visuel et vérification, supprimer les dossiers d’essai, y compris les profils Edge, la base, les journaux, les captures, les fichiers convertis, les copies et leurs empreintes. Le banc ne supprime aucun répertoire automatiquement. Si le banc a été tué brutalement, vérifier la lettre temporaire et n’appeler `server/tools/subst-test.py detach` qu’avec le dossier `subst-vitrine` de cet essai.

Le banc crée un compte par l’API avant de se connecter à la page d’Immich. Il garde les réglages de conversion de la version livrée. La carte et le géocodage inverse sont désactivés pour ces essais. Le bouton d’envoi ouvre le sélecteur d’Edge pour chaque copie. La réponse du serveur et l’apparition dans la photothèque sont toutes deux requises. Une deuxième série est créée par l’API des bibliothèques externes avec les mêmes copies locales. Enfin, la première vidéo est copiée sur le lecteur temporaire décrit plus haut.

Deux profils Edge distincts permettent de tester le propriétaire et un invité. Le navigateur limite la résolution des noms et dirige le trafic hors boucle locale vers un proxy de refus sans relais. Le banc observe les URL sans intercepter les corps d’envoi volumineux. Il vérifie l’archive réellement téléchargée par le bouton de la page, sa table des entrées, les CRC et la présence du fichier de lecture. Il ouvre l’aide du propriétaire depuis le menu du compte, puis télécharge les sources. Côté invité, il utilise les boutons de l’album, du formulaire de mot de passe, de l’album déverrouillé et du partage individuel. Chaque bouton doit déclencher un téléchargement natif, sans navigation du routeur ni nouvelle erreur de console. Chaque archive est comparée à celle de l’installation.

Les métriques dans `mesures.json` concernent le dossier d’essai. Conserver ce fichier localement jusqu’au dépouillement.

- `mesure-conversions.py` repère les sorties MP4 créées par FFmpeg dans `encoded-video`. Les mesures vont de la première détection du processus à sa disparition. Le contrôle final exige aussi la confirmation de succès d’Immich et mesure le fichier produit.
- `peakMiB` correspond au plus grand pic de mémoire privée engagée rapporté pour FFmpeg. `stackMiB` est la plus grande somme instantanée des octets privés de l’hôte et de ses descendants. Ces mesures excluent Edge. Les compteurs de temps processeur sont divisés par le temps réel et le nombre de processeurs logiques. `groupPercent` couvre le rôle de traitement et ses enfants, `ffmpegPercent` la conversion seule. La période visée est de 250 ms. Un processus qui démarre et s’arrête entre deux relevés peut échapper à la mesure.
- Les mesures du lecteur commencent une fois la lecture engagée. `boot` inclut la navigation. Comparer `advance` et `seconds`, puis regarder les événements d’attente, les images perdues et les déplacements. `stallMs` estime la stagnation par échantillonnage et peut manquer des interruptions brèves. Pour le HLS, vérifier les segments, le niveau de qualité et le passage en priorité de lecture. Un essai avec un dossier local sous `R:` ne mesure ni le réseau ni le cache d’un fournisseur.
- La collecte réseau concerne les onglets pilotés. Une réponse 401 de l’API du partage et son diagnostic réseau sont attendus à l’ouverture du formulaire protégé. Le banc exige aussi que le mot de passe donne accès à l’album. Examiner chaque annulation, notamment celles liées aux changements de page, aux requêtes vidéo par plage et aux téléchargements pris en charge par Edge. Une réponse HTTP et une progression de la position ne suffisent pas à constater la qualité de l’image. Examiner les captures du média seul sur la machine de test.

## Publication des vidéos et reprises

Ces deux exercices utilisent les copies du parcours précédent et le même interpréteur Python. Chaque exécution crée ses propres données. N’indiquer aucun chemin de données existant. Les photographies, les vidéos, les journaux du serveur et les copies altérées restent privés et doivent être effacés après le contrôle des empreintes.

```powershell
node .\tests\web\ressources.mjs C:\essai\Programme C:\essai\normal C:\essai\copie\Photos normal
node .\tests\web\ressources.mjs C:\essai\Programme C:\essai\pression C:\essai\copie\Photos pression 390
```

- Le premier exercice utilise les réglages d’origine. Il mesure les trois conversions d’une bibliothèque de onze éléments et altère 768 Kio au milieu d’une copie supplémentaire de la première vidéo. Il vérifie que cette copie donne encore au moins 300 images. Pour la deuxième vidéo, `plage.py` lit le début d’une réponse HTTP 206 par une petite fenêtre TCP. Il vérifie que le fichier est réellement ouvert, maintient la connexion, refuse le partage en suppression avec un second handle Windows jusqu’à trois secondes après la disparition de FFmpeg, puis termine la lecture HTTP. L’ancien contenu doit correspondre par SHA‑256 et le nouveau fichier doit avoir une autre identité NTFS. Le banc modifie la résolution cible pour que les versions diffèrent. Il compare le contenu de la réponse à une requête avec l’ancien ETag dans `If-Range` au nouveau fichier complet.
- Pour le deuxième exercice, placer **le banc entier**, Node et tous ses enfants, dans un Job Windows x64 limité à 1 930 Mio de mémoire engagée. C’est une contrainte volontaire du banc. Le script `pression.py` refuse de réserver de la mémoire si cette limite est absente. La commande prépare d’abord une version complète du ProRes, puis réserve temporairement le nombre de Mio passé en dernier argument. Adapter cette quantité au coût à vide de l’instance si nécessaire. L’essai échoue si le premier encodage est incomplet, si la pénurie ne survient pas ou si elle empêche le serveur de répondre. Attendre les deux délais réels de deux minutes. Le travail doit apparaître dans les échecs de la file après le troisième essai. Le MP4 initial doit garder son empreinte et ses 312 images. Le banc libère ensuite la mémoire et demande la reconversion.
