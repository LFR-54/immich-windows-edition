// Outil de l'éditeur. Rien n'est téléversé. Exécuter avec le Node fourni, sur un disque NTFS de confiance.
import { execFileSync } from 'node:child_process';
import { createHash, createPrivateKey, generateKeyPairSync, sign, verify } from 'node:crypto';
import { createReadStream, createWriteStream } from 'node:fs';
import { link, mkdir, mkdtemp, open, readFile, realpath, rename, rm, rmdir, stat, unlink, writeFile } from 'node:fs/promises';
import { basename, dirname, isAbsolute, join, relative, resolve, sep } from 'node:path';
import { pipeline } from 'node:stream/promises';
import { fileURLToPath } from 'node:url';

const repository = await realpath(fileURLToPath(new URL('../', import.meta.url)));
function inside(parent, path) {
  const part = relative(parent, path);
  return !isAbsolute(part) && part !== '..' && !part.startsWith('..' + sep);
}
async function outside(path) {
  if (inside(repository, await realpath(path))) throw new Error('Conservez les clés et les publications hors du dépôt.');
}

async function newKey(file) {
  if (process.platform !== 'win32') throw new Error('La création de clé nécessite les ACL de Windows.');
  const folder = dirname(file);
  await mkdir(folder, { recursive: true });
  await outside(folder);
  const temp = await mkdtemp(join(folder, '.iwe-'));
  const privateFile = join(temp, 'cle.pem');
  try {
    const run = (name, args) => execFileSync(join(process.env.SystemRoot, 'System32', name + '.exe'), args,
      { encoding: 'utf8', windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
    const sid = run('whoami', ['/user', '/fo', 'csv', '/nh']).match(/"S-\d+(?:-\d+)+"\s*$/)?.[0].trim().slice(1, -1);
    if (!sid) throw new Error('Compte Windows introuvable.');
    // Aucun octet secret avant les deux ACL. Le lien NTFS conserve celle du fichier et refuse tout écrasement.
    run('icacls', [temp, '/inheritance:r', '/grant:r', '*' + sid + ':(OI)(CI)F']);
    await writeFile(privateFile, '', { flag: 'wx' });
    run('icacls', [privateFile, '/inheritance:r', '/grant:r', '*' + sid + ':F']);
    const { privateKey, publicKey } = generateKeyPairSync('ec', { namedCurve: 'prime256v1' });
    const pem = privateKey.export({ format: 'pem', type: 'pkcs8' });
    await writeFile(privateFile, pem, { flag: 'r+', flush: true });
    await link(privateFile, file);
    console.log(publicKey.export({ format: 'der', type: 'spki' }).toString('base64'));
  } finally {
    await rm(privateFile, { force: true });
    await rmdir(temp);
  }
}

async function publisher() {
  const file = process.env.IWE_KEY;
  if (!file) throw new Error('IWE_KEY doit désigner la clé privée de l’éditeur.');
  await outside(file);
  let pem;
  try {
    if ((await stat(file)).size > 4096) throw new Error();
    pem = await readFile(file);
    if (pem.toString('ascii', 0, 27) !== '-----BEGIN PRIVATE KEY-----') throw new Error();
    const key = createPrivateKey({ key: pem, format: 'pem', type: 'pkcs8' });
    if (key.asymmetricKeyType !== 'ec' || key.asymmetricKeyDetails.namedCurve !== 'prime256v1') throw new Error();
    return key;
  } catch {
    throw new Error('Clé de signature incorrecte. Format attendu PKCS#8 PEM, ECDSA P-256.');
  } finally {
    pem?.fill(0);
  }
}

async function digest(file) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(file)) hash.update(chunk);
  return hash.digest('hex');
}

async function publish(source, folder, path) {
  const file = basename(source);
  const version = /^Immich-Windows-Edition-((?:0|[1-9]\d{0,8})(?:\.(?:0|[1-9]\d{0,8})){2}\.[1-9]\d{0,8})-x64\.exe$/.exec(file)?.[1];
  if (!version) throw new Error('Nom attendu de la forme Immich-Windows-Edition-4.0.1.2-x64.exe.');
  const key = await publisher();
  const size = (await stat(source)).size;
  if (!Number.isSafeInteger(size) || size === 0) throw new Error('Installateur vide ou trop grand.');
  if ((await stat(path)).size > 8192) throw new Error('Les notes dépassent 8 Kio.');
  const notes = new TextDecoder('utf-8', { fatal: true }).decode(await readFile(path)).trim();
  if (!notes) throw new Error('Les notes sont vides.');
  await mkdir(folder, { recursive: true });
  await outside(folder);
  if (inside(await realpath(folder), await realpath(process.env.IWE_KEY))) {
    throw new Error('Clé privée dans le dossier publié. Déplacez-la et examinez son exposition avant de poursuivre.');
  }
  const lock = join(folder, '.iwe-publication');
  const handle = await open(lock, 'wx');
  let temp;
  try {
    temp = await mkdtemp(join(folder, '.iwe-'));
    const copy = join(temp, file);
    await pipeline(createReadStream(source), createWriteStream(copy, { flags: 'wx', flush: true }));
    if ((await stat(copy)).size !== size) throw new Error('La taille de l’installateur a changé pendant la copie.');
    const sha256 = await digest(copy);
    const data = Buffer.from(JSON.stringify({ version, notes, file, size, sha256 }, null, 2) + '\n');
    const signature = sign('sha256', data, { key, dsaEncoding: 'ieee-p1363' });
    if (signature.length !== 64 || !verify('sha256', data, { key, dsaEncoding: 'ieee-p1363' }, signature)) {
      throw new Error('Signature non vérifiable.');
    }
    const manifest = 'latest.json', sig = manifest + '.sig';
    await writeFile(join(temp, manifest), data, { flag: 'wx', flush: true });
    await writeFile(join(temp, sig), signature, { flag: 'wx', flush: true });
    // Un numéro de version désigne toujours les mêmes octets. Lien exclusif sur le même volume.
    try {
      await link(copy, join(folder, file));
    } catch (error) {
      if (error.code !== 'EEXIST') throw error;
      if (await digest(join(folder, file)) !== sha256) throw new Error('Une autre image de cette version existe déjà.');
    }
    await rename(join(temp, sig), join(folder, sig));
    await rename(join(temp, manifest), join(folder, manifest));
    console.log(file, size, sha256);
  } finally {
    await handle.close();
    try {
      if (temp) await rm(temp, { recursive: true, force: true });
    } finally {
      await unlink(lock);
    }
  }
}

const args = process.argv.slice(2);
try {
  if (args[0] === '--new-key' && args.length === 2) await newKey(resolve(args[1]));
  else if (args.length === 3 && !args[0].startsWith('-')) await publish(...args.map(arg => resolve(arg)));
  else throw new Error('node publish.mjs --new-key <fichier> ou node publish.mjs <installateur> <dossier> <notes>');
} catch (error) {
  console.error(error.code ? 'Publication interrompue (' + error.code + ').' : error.message);
  process.exitCode = 1;
}
