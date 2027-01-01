// Seule cette partie de la documentation accompagne le programme et l'archive publique.
export const guideFiles = new Set(['index.html', 'english.html', 'guide.css', 'images/logo.svg']);
for (const [names, themes] of [
  [['accueil', 'ressources', 'partage', 'mises-a-jour'], ['clair', 'sombre']],
  [['home', 'resources', 'sharing', 'updates'], ['light', 'dark']],
]) {
  for (const name of names) for (const theme of themes) guideFiles.add('images/' + name + '-' + theme + '.png');
}

export function checkGuide(names) {
  const present = new Set(names);
  for (const name of present) if (!guideFiles.has(name)) throw Error('Fichier hors guide ' + name);
  for (const name of guideFiles) if (!present.has(name)) throw Error('Guide incomplet, fichier absent ' + name);
}
