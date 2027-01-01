// node guide.mjs <program> <new work folder> <test-assets> [folder for the images]
//
// Follows the setup of a server in Edge, in French, then rebuilds a new computer from the copy. The
// last argument receives three images.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { Bench, check, finish, need, sleep, until } from '../host/bench.mjs';
import { edge } from './edge.mjs';

const [root, work, corpus, images] = process.argv.slice(2);
if (!root || !work || !corpus || existsSync(work)) throw Error('Give a program, a new work folder and the public corpus');
// A short path, so that the image of the guide looks like what the user types.
const photos = 'C:\\Photos';
if (existsSync(photos)) throw Error(`${photos} already exists: nothing will be written there`);

const q = JSON.stringify;
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const owner = { email: 'camille@exemple.fr', password: 'essai-du-guide-2027' };
const dialog = "[...document.querySelectorAll('[role=dialog]')].at(-1)";

mkdirSync(work, { recursive: true });
mkdirSync(photos);
const nature = join(corpus, 'albums/nature');
for (const name of readdirSync(nature)) copyFileSync(join(nature, name), join(photos, name));
copyFileSync(join(corpus, 'formats/raw/Panasonic/DMC-GH4/4_3.rw2'), join(photos, 'lumix.rw2'));
const expected = readdirSync(photos).length;

const hosts = [];
const machine = async (name) => {
  const host = await Bench.create(root, join(work, name));
  hosts.push(host);
  await host.launch();
  await host.start(300);
  return host;
};
const login = (host) =>
  until(async () => {
    host.token = undefined;
    try {
      host.token = (await host.api('POST', '/auth/login', owner)).accessToken;
      return true;
    } catch {
      return false;
    }
  }, 60, 500);

/** A tab, with the gestures of the guide: fill in a field, click on a text. */
async function tab(browser, apart = false) {
  const page = await browser.tab(apart);
  await page.send('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: 'light' }] });
  page.text = () => page.evaluate("document.body.innerText.replace(/\\s+/g,' ')");
  page.sees = (text, seconds = 15) => page.wait(`document.body.innerText.includes(${q(text)})`, seconds).then(() => true, () => false);
  page.fill = async (selector, value, index = 0) => {
    await page.wait(`!!document.querySelectorAll(${q(selector)})[${index}]`, 15);
    await page.evaluate(`(()=>{const input=document.querySelectorAll(${q(selector)})[${index}];input.focus();input.value=${q(value)};
      for(const event of ['input','change'])input.dispatchEvent(new Event(event,{bubbles:true}));})()`);
  };
  // The "Réussi" message covers the buttons at the top: the guide asks to wait until it goes away.
  page.calm = () => page.wait("!document.body.innerText.includes('Réussi')", 20);
  page.press = async (label, index = -1) => {
    await page.click(`[...document.querySelectorAll('button,a')].filter(b=>[b.innerText?.trim(),b.ariaLabel,b.title].includes(${q(label)})&&b.getBoundingClientRect().width>0).at(${index})`);
    await sleep(1500);
  };
  page.picture = async (name, element) => {
    if (!images) return;
    const box = element
      ? await page.evaluate(`(()=>{const r=(${element}).getBoundingClientRect(),edge=16;return {x:r.x+edge,y:r.y+edge,width:r.width-2*edge,height:r.height-2*edge};})()`)
      : await page.evaluate('({x:0,y:0,width:innerWidth,height:innerHeight})');
    const { data } = await page.send('Page.captureScreenshot', { format: 'png', clip: { ...box, scale: 1.5 } });
    writeFileSync(join(images, `${name}.png`), Buffer.from(data, 'base64'));
  };
  return page;
}

let browser, page;
try {
  const first = await machine('first');
  const base = `http://127.0.0.1:${first.port}`;
  browser = await edge('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', work, { locale: 'fr-FR' });
  page = await tab(browser);

  console.log('— 2. Accounts');
  await page.go(`${base}/auth/register`);
  await page.fill('input[type=email]', owner.email);
  for (const index of [0, 1]) await page.fill('input[type=password]', owner.password, index);
  await page.fill('input[autocomplete=name]', 'Camille');
  await page.click("document.querySelector('button[type=submit]')");
  await page.wait("location.pathname==='/auth/login'");
  await page.fill('input[type=email]', owner.email);
  await page.fill('input[type=password]', owner.password);
  await page.click("document.querySelector('button[type=submit]')");
  await page.wait("location.pathname.startsWith('/auth/onboarding')");
  for (let i = 0; i < 12 && (await page.evaluate("location.pathname.startsWith('/auth/onboarding')")); i++) {
    await sleep(900);
    await page.evaluate("document.querySelector('.place-content-end button')?.click()");
  }
  need('administrator account', await login(first));
  await page.sees('Photos');
  await sleep(1500);
  check('no FUTO Backups button', !/not backed up|set up backups/i.test(await page.text()));
  await page.click("[...document.querySelectorAll('button')].filter(b=>{const r=b.getBoundingClientRect();return r.top<70&&r.right>1200}).at(-1)");
  await sleep(700);
  await page.press('Administration');
  await page.press('Utilisateurs');
  await page.press('Créer un utilisateur');
  await page.fill('[role=dialog] input[type=email]', 'alex@exemple.fr');
  for (const index of [0, 1]) await page.fill('[role=dialog] input[type=password]', 'provisoire-2027', index);
  await page.fill('[role=dialog] input:not([type=email],[type=password],[type=number])', 'Alex');
  await page.fill('[role=dialog] input[type=number]', '10');
  check('password change offered', await page.sees("Demander à l'utilisateur de changer son mot de passe lors de sa première connexion"));
  await page.press('Créer');
  const alex = await until(async () => (await first.api('GET', '/admin/users')).find((user) => user.name === 'Alex'), 15);
  check('second account, with its quota', alex?.quotaSizeInBytes === 10 * 2 ** 30, alex?.quotaSizeInBytes);
  check('no Backups page in the menu either', !(await page.evaluate("[...document.querySelectorAll('nav a, aside a')].some(a=>/\\/admin\\/backups/.test(a.href))")));

  console.log('— 3. External library');
  await page.press('Bibliothèques externes');
  await page.press('Créer une bibliothèque');
  await page.press('Créer');
  const [library] = await until(async () => {
    const all = await first.api('GET', '/libraries');
    return all.length && all;
  }, 15);
  await first.api('PUT', `/libraries/${library.id}`, { name: 'Mes photos' });
  await page.go(`${base}/admin/library-management/${library.id}`);
  await page.sees('Dossiers');
  await page.press('Ajouter', 0);
  await page.fill('[role=dialog] input', photos);
  await page.press('Ajouter');
  await page.calm();
  await page.press('Analyser');
  const counted = await until(async () => (await first.api('GET', `/libraries/${library.id}/statistics`)).total === expected, 60, 500);
  check(`${expected} photos found, Lumix RAW included`, counted);
  const assets = (await first.api('POST', '/search/metadata', { size: 100 })).assets.items;
  check('previews ready', await until(async () => (await Promise.all(assets.map(({ id }) => first.thumbnail(id)))).every((file) => file?.length), 90, 1000));
  await page.go(`${base}/admin/library-management/${library.id}`);
  await page.sees('Mes photos');
  await sleep(1500);
  await page.picture('bibliotheque');

  console.log('— 5. Sharing');
  const album = await first.album('Week-end en montagne');
  const chosen = assets.filter(({ originalFileName }) => /falcon|torcal|ridge|fir|anemones/.test(originalFileName)).map(({ id }) => id);
  await first.api('PUT', `/albums/${album.id}/assets`, { ids: chosen });
  await page.go(`${base}/albums/${album.id}`);
  await page.sees('Mardi', 5);
  await page.press('Partager');
  await page.press('Ajouter un utilisateur');
  await page.click(`[...${dialog}.querySelectorAll('*')].filter(e=>e.innerText?.includes('alex@exemple.fr')).at(-1)`);
  await sleep(500);
  await page.press('Ajouter');
  check('invited as an editor', await page.sees('Éditeur'));
  await page.calm();
  await page.picture('partager', dialog);
  await page.press('Créer le lien');
  await page.fill('[role=dialog] input[type=password]', 'montagne');
  await page.press('dans 30 jours');
  await page.click(`[...${dialog}.querySelectorAll('*')].filter(e=>e.innerText?.trim()==='Afficher les métadonnées').at(-1)?.closest('div:has([role=switch],button)')?.querySelector('[role=switch],button')`);
  await sleep(600);
  await page.picture('lien', dialog);
  await page.click(`${dialog}.querySelector('button[type=submit]')`);
  await sleep(1500);
  const [link] = await first.api('GET', '/shared-links');
  const days = (new Date(link.expiresAt) - Date.now()) / 86_400_000;
  check('password, 30 days, without metadata', Boolean(link.password) && days > 27 && days < 32 && !link.showMetadata, `${days.toFixed(1)} days`);
  console.log('      download allowed with this setting:', link.allowDownload);

  const visitor = await tab(browser, true);
  await visitor.go(`${base}/share/${link.key}`);
  check("the guest must give the password", await visitor.sees('Mot de passe obligatoire'));
  await visitor.fill('input[type=password]', 'montagne');
  await visitor.click("document.querySelector('button[type=submit]')");
  check("then sees the album", await visitor.wait(`[...document.images].filter(i=>i.naturalWidth>100).length>=${chosen.length}`, 20).then(() => true, () => false));
  await page.go(`${base}/sharing`);
  await page.press('Liens partagés');
  await page.press('Supprimer le lien');
  await page.click(`[...${dialog}.querySelectorAll('button')].at(-1)`);
  check('link deleted', await until(async () => !(await first.api('GET', '/shared-links')).length, 10));
  await visitor.go(`${base}/share/${link.key}`);
  check('it no longer answers', await visitor.sees('Invalid share key'));

  console.log('— 6. Backup, restore');
  const sent = ['albums/text/craft-beer.jpg', 'formats/raw/Ricoh/GR3/Ricoh_GR3-450.DNG'].map((name) => join(corpus, name));
  const ids = [];
  for (const file of sent) ids.push(await first.upload(file));
  await first.api('PUT', `/albums/${album.id}/assets`, { ids });
  // Immich files a photo by date after receiving it. A backup made before that only knows its old place.
  const filed = ({ originalPath }) => originalPath.includes('/library/');
  check('photos filed by date', await until(async () => (await Promise.all(ids.map((id) => first.api('GET', `/assets/${id}`)))).every(filed), 120, 500));
  const backup = await first.backUp();
  await first.api('DELETE', `/albums/${album.id}`);
  check('album deleted', (await first.albums()) === '');
  const restored = await first.outcome({ cmd: 'restore', name: backup.name });
  await login(first);
  check('restored', restored.good && (await first.albums()) === 'Week-end en montagne', restored.seconds);

  console.log('— 6. Copy');
  const copy = join(work, 'copy');
  mkdirSync(copy);
  await first.save({ copy: { folder: copy } });
  const before = (await first.status()).copy.last;
  await first.ask({ cmd: 'copy' });
  const copied = await until(async () => {
    const state = (await first.status()).copy;
    return !state.running && (state.error || state.last !== before) && state;
  }, 60);
  check('photos and backups copied', copied && !copied.error && copied.files > 0 && existsSync(join(copy, 'backups', backup.name)), JSON.stringify(copied));
  check('without the previews', !existsSync(join(copy, 'media/thumbs')) && !existsSync(join(copy, 'media/encoded-video')));
  await first.quit();

  console.log('— 6. New computer');
  const second = await machine('new');
  await second.stop();
  for (const part of ['media', 'backups']) spawnSync('robocopy', [join(copy, part), join(second.data, part), '/E']);
  await second.start(120);
  const again = await second.outcome({ cmd: 'restore', name: backup.name });
  await login(second);
  check('everything is back', again.good && (await second.albums()) === 'Week-end en montagne', again.seconds);
  for (const [index, id] of ids.entries()) {
    const { originalFileName, originalPath } = await second.api('GET', `/assets/${id}`);
    const file = await fetch(`http://127.0.0.1:${second.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${second.token}` } });
    const same = sha(Buffer.from(await file.arrayBuffer())) === sha(readFileSync(sent[index]));
    check(`${originalFileName} identical, read in the new installation`, same && originalPath.toLowerCase().includes('/new/'));
  }
  // Same address, same database: the browser session is valid on the new computer too.
  await page.go(`http://127.0.0.1:${second.port}/admin/queues`);
  check('"Génération des miniatures" queue', await page.evaluate("/génération des miniatures/i.test(document.body.innerText)") || (await page.sees('Miniatures')));
  await page.press('Tout', 0);
  const all = (await second.api('POST', '/search/metadata', { size: 100 })).assets.items;
  check('previews made again', await until(async () => (await Promise.all(all.map(({ id }) => second.thumbnail(id)))).every((file) => file?.length), 120, 1000), all.length);
} catch (error) {
  await page?.screenshot('failure').catch(() => {});
  console.log((await page?.text().catch(() => ''))?.slice(0, 600));
  throw error;
} finally {
  await browser?.close();
  for (const host of hosts) if (host.host.exitCode === null) await host.quit();
  rmSync(photos, { recursive: true, force: true });
}
finish();
