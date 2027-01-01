# Immich Windows Edition · IA locale d’Immich 4.0.1

Le dossier construit se déplace avec la version du programme. Aucun Python système, pip, outil de compilation, service ou accès réseau n’est requis pour copier les fichiers. Les modèles se chargent séparément.

## Construire

Depuis PowerShell, avec une destination inexistante et des chemins courts pour la préparation.

```powershell
.\ml\build.ps1 -Source C:\iwe\src\immich\machine-learning -Cache C:\iwe\astra\ia\cache -Git C:\iwe\tools\git\cmd\git.exe -Destination C:\iwe\build\out\ml
```

- Le mode par défaut est hors ligne. Ajouter `-Online` uniquement sur le poste de préparation pour compléter le cache. [wheels.json](wheels.json) fixe les URL HTTPS et SHA-256 de CPython embarqué 3.14.11 x64, de 32 roues Python et des constantes et de la licence [immich-app/ml-models](https://github.com/immich-app/ml-models/tree/0de5234e6cc35ebc24edf6251e151df784559cb9). L’assembleur vérifie aussi l’empreinte des fichiers Python [Immich 4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a/machine-learning). Il applique [windows.patch](windows.patch) à une copie dédiée.
- Les DLL `msvcp140.dll` et `msvcp140_1.dll` x64 sont nécessaires à ONNX Runtime. Si elles sont absentes de Windows, le constructeur autorisé peut fournir `-Crt <dossier x64 Microsoft.VC*.CRT>` pour les inclure près de `python.exe`. Utiliser uniquement des fichiers de provenance vérifiée dont la redistribution est permise par la [licence Microsoft](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170). L’option accepte les fichiers du constructeur tels quels. L’assembleur conserve les deux DLL `vcruntime140*.dll` de CPython.
- Conserver les licences, la source correspondante du portage et les entrées verrouillées pour reproduire une version diffusée. Les tests, en-têtes et outils ONNX de conversion sont exclus du paquet.

## Exécuter

[Le relais de l’hôte](../host/src/ml.rs) lance `python\python.exe -I start.py` depuis `ml` avec `IMMICH_HOST=127.0.0.1`, `IMMICH_PORT` éphémère, `MACHINE_LEARNING_WORKERS=1` et `MACHINE_LEARNING_CACHE_FOLDER` absolu et persistant. Il maintient le service hors du réseau local, contrôle son Job Windows et ferme celui-ci après inactivité. Seul le serveur Immich doit être publié. `GET /ping` du processus renvoie `pong` après démarrage. Les requêtes d’inférence `POST /predict` sont traitées une à une. La recherche textuelle et l’analyse visuelle se relaient en mémoire. Le vocabulaire multilingue est chargé avant la session ONNX du modèle textuel pour éviter de superposer leur pic d’allocation. L’intégrité du vocabulaire et des poids est vérifiée avant le chargement.

Pendant la première utilisation, [vitrine_models.py](vitrine_models.py) télécharge les seuls composants nécessaires depuis les dépôts Immich de Hugging Face. [models.json](models.json) fixe révision, chemin, longueur et SHA-256 pour chaque fichier. Les transferts passent par un fichier temporaire privé suivi d’un remplacement après validation. Chaque chargement à froid vérifie les empreintes. Laisser de l’espace pour le fichier en cours en plus du cache existant lors d’une réparation.

| Fonction | Modèle accepté | Octets du cache complet |
| --- | --- | ---: |
| Recherche par image et texte | [ViT-B-16-SigLIP2__webli](https://huggingface.co/immich-app/ViT-B-16-SigLIP2__webli) | 1 139 856 153 |
| Visages | [buffalo_l](https://huggingface.co/immich-app/buffalo_l) | 191 352 133 |
| Texte des images | [PP-OCRv5_mobile](https://huggingface.co/immich-app/PP-OCRv5_mobile) | 20 917 471 |

Les poids sont absents de l’installation. Vérifier les droits avant usage. [InsightFace](https://github.com/deepinsight/insightface#license) réserve ses modèles préentraînés à la recherche non commerciale, sauf autorisation distincte. Laisser la reconnaissance faciale désactivée hors de ce cadre. Les modèles personnalisés, GPU et les anciens poids Immich sont hors du profil CPU livré.

Une installation sans accès ultérieur à Internet peut recevoir une copie préparée des fichiers sous `<cache>\<task>\<nom>\v2\<chemin du manifeste>`. Le processus accepte `VITRINE_ML_OFFLINE=1` pour interdire les téléchargements et rejeter tout fichier absent ou incorrect. Cette variable s’applique au processus Python lancé par le banc. L’hôte actuel filtre son environnement.

## Vérifier

Avec une copie du jeu public [immich-app/test-assets](https://github.com/immich-app/test-assets) et les poids présents, la commande suivante lance le vrai service dans un Job temporaire sur la boucle locale avec plafonds de 25 % CPU et 1 500 Mio de mémoire engagée. La fermeture du Job et la disparition du processus sont vérifiées. Les temps chauds par modèle sont les médianes de trois passages. Les mesures dépendent du processeur, du contenu des images et du cache disque Windows.

```powershell
& C:\iwe\build\out\ml\python\python.exe -I -B .\ml\test.py C:\iwe\src\test-assets C:\iwe\astra\ia\models
```
