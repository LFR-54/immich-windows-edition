import assert from 'node:assert/strict';
import { randomUUID, createHash } from 'node:crypto';
import { mkdirSync, existsSync, readFileSync, writeFileSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import { edge, until } from './edge.mjs';

const q = JSON.stringify;
const rect = `e => {
  const b = e.getBoundingClientRect();
  const x = Math.max(0, b.left), y = Math.max(0, b.top);
  return {x, y, width: Math.min(innerWidth, b.right)-x, height: Math.min(innerHeight, b.bottom)-y};
}`;
const video = "document.querySelector('media-controller hls-video,media-controller video')";
const state = `(() => {
  const player = ${video};
  if (!player) return null;
  const v = player.nativeEl ?? player, f = v.getVideoPlaybackQuality();
  return { time:v.currentTime, duration:v.duration, width:v.videoWidth, height:v.videoHeight, error:v.error?.code,
    mode:player.tagName, ready:v.readyState, paused:v.paused, ended:v.ended, level:player.api?.currentLevel,
    frames:f.totalVideoFrames, dropped:f.droppedVideoFrames, waiting:v.dataset.waits ?? '0' };
})()`;
const firstFrame = `(() => {const v=${state}; return v?.time>0 && v.ready>=2 && v.width>0 && v;})()`;
async function crop(tab, work, name, selector) {
  // La capture ne comprend que la partie visible du média, jamais le panneau de localisation.
  const box = await tab.evaluate(`(() => {
    const e=${selector};
    if (!e || document.querySelector('canvas.maplibregl-canvas')) return null;
    const b=(${rect})(e);
    return b.width>250 && b.height>150 && b;
  })()`);
  assert(box);
  const clip = { ...box, scale: Math.min(1, 620 / box.width, 500 / box.height) };
  const { data } = await tab.send('Page.captureScreenshot', { format:'png', clip });
  writeFileSync(join(work, name + '.png'), Buffer.from(data, 'base64'));
}

async function photo(tab, work, address, a, key, log) {
  const id = q(a.id);
  await tab.go(address + '/photos/' + a.id);
  const image = `[...document.images].filter(i => i.src.includes(${id}) && i.naturalWidth >= 900 &&
    i.getBoundingClientRect().width>300 && getComputedStyle(i).visibility !== 'hidden')
    .sort((a,b) => b.naturalWidth - a.naturalWidth)[0]`;
  const size = await tab.wait(`(() => { const i=${image};return i && [i.naturalWidth,i.naturalHeight]; })()`, 50);
  if (key.endsWith('.dng')) assert(size[0] < size[1]);
  await sleep(600);
  // Fermer la fiche persistante si elle était déjà affichée, avant de photographier l'image.
  const { make, model, lensModel } = a.exifInfo;
  assert(make && model);
  const camera = `[...document.querySelectorAll('a[href*="search"]')].find(t=>t.innerText.includes(${q(model)}))`;
  async function toggle() {
    for (const type of ['keyDown', 'keyUp']) {
      await tab.send('Input.dispatchKeyEvent', { type, key:'i', code:'KeyI', windowsVirtualKeyCode:73 });
    }
  }
  if (await tab.evaluate(`!!(${camera})`)) {
    await toggle();
    await tab.wait(`!(${camera})`, 8);
    await sleep(450);
  }
  await crop(tab, work, key, image);
  await toggle();
  await tab.wait(`!!(${camera})`, 10);
  if (lensModel) await tab.wait(`[...document.querySelectorAll('a[href*="search"]')].some(t=>t.innerText.trim()===${q(lensModel)})`, 8);
  else assert(key.endsWith('.dng'));
  assert(!await tab.evaluate("!!document.querySelector('canvas.maplibregl-canvas')"));
  log('Image et fiche', { key, size, make, model, lensModel: lensModel || null });
  await toggle();
  await tab.wait(`!(${camera})`, 8);
}

async function movie(tab, work, url, key, log, hls = false) {
  const from = performance.now(), mark = tab.requests.length;
  const network = () => tab.requests.slice(mark);
  if (typeof url === 'function') await url();
  else await tab.go(url);
  await tab.wait(`!!(${video})`, 30);
  await tab.evaluate(`void (${video}).play().catch(()=>{})`);
  const initial = await tab.wait(firstFrame, 100);
  if (hls && initial.mode !== 'HLS-VIDEO') {
    await tab.evaluate("document.querySelector('media-settings-menu-button')?.click()");
    const auto = `[...document.querySelectorAll('media-settings-menu-item')].find(i=>/auto/i.test(i.innerText||i.textContent))`;
    await tab.wait(`Boolean(${auto})`, 10);
    await tab.evaluate(`(${auto}).click()`);
    await tab.wait(`(${firstFrame})?.mode==='HLS-VIDEO'`, 100);
  }
  const start = await tab.evaluate(state);
  const at = performance.now(), boot = (at - from) / 1000;
  assert(start.duration > 8 && start.frames > 0);
  assert.equal(start.mode, hls ? 'HLS-VIDEO' : 'VIDEO');
  await tab.evaluate(`(() => {const player=${video}, v=player.nativeEl ?? player;
    v.addEventListener('waiting',()=>v.dataset.waits=String(1+Number(v.dataset.waits||0)));})()`);
  let current = start, stall = 0, last = at;
  while (performance.now() - at < 90000) {
    await sleep(180);
    const s = await tab.evaluate(state), now = performance.now();
    assert(s && !s.error && s.mode === start.mode && s.time >= current.time - 0.1);
    if (s.time > current.time + 0.01) last = now;
    stall = Math.max(stall, now - last);
    current = s;
    if (hls ? (s.time > start.duration-0.65 || s.ended) : (s.time >= start.time+5)) break;
  }
  const seconds = (performance.now()-at)/1000, advance = current.time - start.time;
  const manifests = network().filter(r => r.path.endsWith('main.m3u8') && r.status === 200).length;
  const segments = network().filter(r => r.path.includes('seg_') && r.status === 200).length;
  log('Lecture', { key, boot, seconds, advance, stallMs: Math.round(stall), manifests, segments, start, current });
  assert(advance >= 5 && current.frames > start.frames);
  if (hls) assert(manifests && segments);
  else {
    assert(!manifests && network().some(r => r.path.endsWith('/video/playback') && [200,206].includes(r.status)));
    assert(Number(current.waiting) === 0 && stall < 1000 && advance / seconds > 0.89);
  }
  await crop(tab, work, key, video);
  if (hls) return;
  for (const target of [start.duration/2, start.duration-1.6]) {
    const at = performance.now();
    await tab.evaluate(`(() => {const v=${video}; v.currentTime=${target}; void v.play();})()`);
    const next = await tab.wait(`(() => {const v=${state};return v?.ready>=2 && !v.error && v.time>=${target}+0.25 && v.time<${target}+1.5 && v;})()`,20);
    assert(next.frames > current.frames);
    log('Déplacement', { key, target, time:next.time, frames: next.frames, dropped:next.dropped, delayMs: Math.round(performance.now()-at) });
    current = next;
  }
}

const archiveLink = "document.querySelector('a[href=\"/immich-windows-edition-sources.zip\"]')";

async function downloadArchive(tab, { h, work, python, log }, page) {
  const errors = tab.report().consoleErrors.length;
  const downloadPath = join(work, 'download-' + page);
  mkdirSync(downloadPath);
  await tab.send('Page.setDownloadBehavior', { behavior: 'allow', downloadPath });
  const url = await tab.evaluate("location.href");
  await tab.click(archiveLink);
  const zip = join(downloadPath, 'immich-windows-edition-sources.zip');
  await until(() => existsSync(zip), 50);
  const archive = readFileSync(zip);
  const count = Number(execFileSync(python, ['-I', '-B', '-c',
    'import sys,zipfile; z=zipfile.ZipFile(sys.argv[1]); assert z.testzip() is None and "LISEZ-MOI.txt" in z.namelist(); print(len(z.namelist()))', zip],
    { windowsHide: true, encoding: 'utf8' }).trim());
  assert(count > 1);
  assert(archive.equals(readFileSync(join(h.root, 'licences', 'immich-windows-edition-sources.zip'))));
  await sleep(350);
  assert.equal(await tab.evaluate("location.href"), url);
  assert.equal(tab.report().consoleErrors.length, errors);
  log('Sources téléchargées', { page, newErrors:0, bytes: archive.length, entries: count,
    sha256: createHash('sha256').update(archive).digest('hex') });
}

export async function ownerSources(context) {
  const { h, owner } = context;
  await owner.click(`[...document.querySelectorAll('nav button[title]')].find(e=>e.title.includes(${q(h.account.email)}))`);
  await owner.click("[...document.querySelectorAll('button')].find(e=>/Support.*(Feedback|Retours)/i.test(e.innerText))");
  await owner.wait(`${archiveLink}?.download === 'immich-windows-edition-sources.zip'`, 12);
  await downloadArchive(owner, context, 'proprietaire');
}

export async function share({ h, address, sent, pages, work, exe, python, log }) {
  const title = 'Essai de partage';
  const assets = ['asset00.dng', 'asset04.jpg', 'asset05.rw2', 'asset02.mov'].map(name => sent[name].id);
  const album = await h.api('POST', '/albums', { albumName: title, assetIds: assets });
  const create = password => h.api('POST', '/shared-links', {
    albumId: album.id, type: 'ALBUM', allowDownload: false, showExif: false, password,
  });
  const password = randomUUID();
  const open = await create(), locked = await create(password);
  const individual = await h.api('POST', '/shared-links', {
    type:'INDIVIDUAL', assetIds:assets.slice(0, 3), allowDownload:false, showExif:false,
  });
  const browser = await edge(exe, work, { largeFiles: true });
  try {
    const guest = await browser.tab();
    pages.push(guest);
    const button = async () => {
      await guest.wait(`(() => {const e=${archiveLink};return e?.ariaLabel && e.download==='immich-windows-edition-sources.zip' && e.getBoundingClientRect().width>0;})()`, 12);
    };
    const albumReady = async () => {
      await guest.wait(`document.body.innerText.includes(${q(title)})`, 30);
      await guest.wait(`${q(assets)}.every(id => [...document.images].some(i=>i.src.includes(id)&&i.naturalWidth>0))`, 45);
      await button();
    };
    const url = address + '/share/' + open.key;
    await guest.go(url);
    await albumReady();
    assert(!await guest.evaluate("!!document.querySelector('canvas.maplibregl-canvas,input[type=password]')"));
    await sleep(600);
    const { data } = await guest.send('Page.captureScreenshot', { format:'png', clip: {
      x:0, y:0, width:1280, height:780, scale:0.52,
    }});
    writeFileSync(join(work, 'album.png'), Buffer.from(data, 'base64'));
    const download = page => downloadArchive(guest, { h, work, python, log }, page);
    await download('album');
    const choose = () => guest.click(`[...document.images].find(i=>i.src.includes(${q(assets[3])})&&i.naturalWidth>0)`);
    await movie(guest, work, choose, 'partage', log);
    await guest.go(address + '/share/' + locked.key);
    await guest.wait("!!document.querySelector('input[type=password]')");
    await button();
    await download('formulaire');
    await guest.evaluate(`(() => {const input=document.querySelector('input[type=password]');
      input.value=${q(password)};input.dispatchEvent(new Event('input',{bubbles:true}));})()`);
    await guest.click("document.querySelector('button[type=submit]')");
    await albumReady();
    await download('deverrouille');
    await guest.go(address + '/share/' + individual.key);
    await button();
    await download('individuel');
    await guest.close();
  } finally { await browser.close(); }
}

export async function view(context) {
  const { h, address, sent, local, distant, owner, work, log } = context;
  let errors = 0;
  async function check(key, task) {
    try { await task(); }
    catch (error) {
      errors++;
      log('Contrôle interrompu', { key, kind: error.name, code: error.code,
        frames: String(error.stack).split('\n').map(s=>s.match(/[\w-]+\.mjs:\d+:\d+/)?.[0]).filter(Boolean) });
    }
  }
  for (const [source, rows] of [['envoi', sent], ['local', local]]) {
    for (const [file, a] of Object.entries(rows)) {
      const key = source + '-' + file;
      if (!file.endsWith('.mov')) await check(key, () => photo(owner, work, address, a, key, log));
    }
  }
  for (const [source, rows] of [['envoi', sent], ['local', local]]) {
    for (const [file, a] of Object.entries(rows)) {
      const key = source + '-' + file;
      if (file.endsWith('.mov')) await check(key, () => movie(owner, work, address + '/photos/' + a.id, key, log));
    }
  }
  await owner.go(address + '/photos');
  await check('distant', async () => {
    const marker = join(work, 'lecture');
    writeFileSync(marker, '');
    const states = [];
    const sample = setInterval(() => h.status().then(s => states.push(s.paused)).catch(() => {}), 400);
    try {
      await movie(owner, work, address + '/photos/' + distant['asset02.mov'].id, 'distant', log, true);
    } finally {
      clearInterval(sample);
      unlinkSync(marker);
      log('Priorité de lecture', { observed: states.includes('playback') });
    }
    assert(states.includes('playback'));
  });
  await check('proprietaire', async () => {
    await owner.go(address + '/photos');
    await ownerSources(context);
  });
  await owner.close();
  await check('partage', () => share(context));
  assert.equal(errors, 0);
}
