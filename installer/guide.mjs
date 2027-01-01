// Only this part of the documentation goes with the program and the public archive.
export const guideFiles = new Set(['index.html', 'english.html', 'guide.css', 'images/logo.svg']);
for (const [names, themes] of [
  [['accueil', 'ressources', 'partage', 'mises-a-jour'], ['clair', 'sombre']],
  [['home', 'resources', 'sharing', 'updates'], ['light', 'dark']],
]) {
  for (const name of names) for (const theme of themes) guideFiles.add('images/' + name + '-' + theme + '.png');
}

export function checkGuide(names) {
  const present = new Set(names);
  for (const name of present) if (!guideFiles.has(name)) throw Error('File outside the guide ' + name);
  for (const name of guideFiles) if (!present.has(name)) throw Error('Incomplete guide, missing file ' + name);
}
