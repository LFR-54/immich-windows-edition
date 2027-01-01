// node parcours.mjs <programme> <travail neuf> <test-assets> <hevc-4k> [msedge.exe] [--remote]
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, writeFileSync, copyFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { execFileSync } from 'node:child_process';
import { setTimeout as sleep } from 'node:timers/promises';
import { randomUUID } from 'node:crypto';
import { Hote } from '../hote/banc.mjs';
import { edge, until } from './edge.mjs';

const remote = process.argv.includes('--remote');
const [root, work, corpus, hevc, exe='C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'] = process.argv.slice(2).filter(arg=>arg!=='--remote');
if (!root || !work || !corpus || !hevc || existsSync(work)) throw Error('Donner un dossier de travail neuf et les chemins du corpus');
mkdirSync(work, {recursive:true});
const driveFolder = resolve(work, 'subst-vitrine');
let mounted = false;
function subst(action) {
  const python = process.env.VITRINE_TEST_PYTHON;
  if (!python || !/^[A-Za-z]:[\\/]/.test(python)) throw Error('Indiquer VITRINE_TEST_PYTHON');
  execFileSync(python, ['-I', '-B', resolve(import.meta.dirname, '../../server/tools/subst-test.py'), action, driveFolder],
    { stdio: 'inherit', windowsHide: true });
}
const h = await Hote.create(root,join(work,'data'),{limits:{cpuPercent:25,playbackPercent:25}});
const command = h.ask.bind(h);
h.ask = async request => {
  let timer;
  try {
    return await Promise.race([
      command(request),
      new Promise((_,fail)=>{timer=setTimeout(()=>fail(Error('Commande sans réponse '+request.cmd)),70000);}),
      ...(h.exited ? [h.exited.then(()=>{if(request.cmd!=='quit')throw Error('Hôte arrêté');})] : []),
    ]);
  } finally { clearTimeout(timer); }
};
const base = 'http://127.0.0.1:'+h.port;
const files = {
  'Photos/faucon.jpg': join(corpus,'albums/nature/prairie_falcon.jpg'),
  'Photos/lumix.RW2':join(corpus,'formats/raw/Panasonic/DMC-GH4/4_3.rw2'),
  'Photos/telephone.heic':join(corpus,'formats/heic/IMG_2682.heic'),
  'Photos/avc.mp4':join(corpus,'videos/eiffel-tower.mp4'),
  'Photos/hevc.mp4':hevc,
  'Photos/fragmented.mp4':join(corpus,'videos/fragmented.mp4')
};
const failures=[], results=[];
let browser, page, guest;
const q=JSON.stringify;
const title = name => name.replace(/[^a-z0-9]/gi,'-');
function log(name,detail='') { console.log('OK',name,detail); results.push({name,detail}); }
async function check(name,task,tab=page) {
  try { const result=await task(); log(name,result); return result; }
  catch(e) {
    failures.push({name,reason:e.message.slice(0,200)});
    console.error('ÉCHEC',name,e.message.slice(0,180));
    if (name.includes('mp4')) {
      console.log(await tab.evaluate(`({videos:[...document.querySelectorAll('video,hls-video')].map(v=>({kind:v.tagName,t:v.currentTime,ready:v.readyState,width:v.videoWidth,error:v.error?.code,playing:!v.paused,src:v.currentSrc?.split('?')[0].split('/').pop()})), options:[...document.querySelectorAll('media-settings-menu-item')].map(i=>i.textContent.trim().slice(-60)),menu:document.querySelectorAll('media-rendition-menu').length})`).catch(()=>null));
      console.log(tab.requests.filter(r=>r.path.includes('/video/')).slice(-8).map(r=>[r.path.split('/').pop(),r.status]));
    }
    await tab?.screenshot('erreur-'+title(name)).catch(()=>{});
  }
}
async function setInput(tab,selector,value,index=0) {
  await tab.wait(`!!document.querySelectorAll(${q(selector)})[${index}]`);
  await tab.evaluate(`(()=>{ const input=document.querySelectorAll(${q(selector)})[${index}];
    input.focus(); input.value=${q(value)}; input.dispatchEvent(new Event('input',{bubbles:true}));
    input.dispatchEvent(new Event('change',{bubbles:true})); })()`);
}
async function joinLibrary() {
  const folder=remote ? join(driveFolder,'Photos') : join(work,'Local');
  mkdirSync(folder,{recursive:true});
  for(const [name,file] of Object.entries(files)) copyFileSync(file,join(folder,name.split('/').at(-1)));
  // Both roles received their local drive list before the test letter became available.
  if (remote) {
    subst('attach');
    mounted=true;
  }
  const settings=await h.api('GET','/system-config');
  if (!remote) settings.ffmpeg.transcode='disabled';
  settings.ffmpeg.realtime.enabled=true;
  await h.api('PUT','/system-config',settings);
  const user=await h.api('GET','/users/me');
  const library=await h.api('POST','/libraries',{ownerId:user.id,name:remote?'Distant':'Local',importPaths:[remote?'R:/Photos':resolve(folder).replaceAll('\\','/')]});
  await h.api('POST','/libraries/'+library.id+'/scan');
  const expected=Object.keys(files).length;
  const assets=await until(async()=>{
    const res=await h.api('POST','/search/metadata',{size:100,withExif:true});
    const rows=res.assets.items.filter(a=>a.originalPath.includes(remote ? 'R:/Photos/' : '/Local/'));
    return rows.length>=expected && Object.fromEntries(rows.map(a=>[a.originalFileName,a]));
  },180,800);
  await until(async()=>{
    for (const asset of Object.values(assets)) if (!(await h.thumbnail(asset.id))?.length) return false;
    return true;
  },240,1200);
  const enabled=(await h.api('GET','/public/config')).ffmpeg?.realtime?.enabled;
  log('Bibliothèque', {items:Object.keys(assets),enabled});
  return assets;
}
const el = selector => `document.querySelector(${q(selector)})`;
const videoState = `(()=>{const v=document.querySelector('media-controller hls-video,media-controller video'); return v && {
  tag:v.tagName,seconds:v.currentTime,ready:v.readyState,width:v.videoWidth,error:v.error?.code,
  quality:v.api?.currentLevel, levels:v.api?.levels?.length };})()`;
const playing = `(()=>{const s=${videoState};return s?.seconds>0 && s?.ready>=2 && s?.width>0 && s;})()`;
const manifest = req=>req.path.endsWith('/video/stream/main.m3u8');
const range = req=>/\/(video\/playback|original)$/.test(req.path) && [200,206].includes(req.status);
async function openVideo(tab,url,mode) {
  const mark=tab.requests.length;
  const network=()=>tab.requests.slice(mark);
  await tab.go(url);
  await tab.wait(`!!(${videoState})`);
  await tab.evaluate(`void document.querySelector('media-controller hls-video,media-controller video').play().catch(()=>{})`).catch(()=>{});
  if (mode==='direct') {
    const state=await tab.wait(playing,50);
    assert(network().some(range),'aucune lecture ordinaire');
    assert(!network().some(manifest),'transcodage direct inattendu');
    return state;
  }
  if (mode==='fallback' || mode==='quality' || mode==='fragmented-local') {
    await tab.wait(playing,22);
    await tab.evaluate(`document.querySelector('media-settings-menu-button')?.click()`);
    const auto=`Array.from(document.querySelectorAll('media-settings-menu-item')).find(i=>/auto/i.test(i.innerText||i.textContent))`;
    await tab.wait(`Boolean(${auto})`,10);
    await tab.evaluate(`(${auto}).click()`);
    if (mode==='fallback') {
      await until(()=>network().some(r=>manifest(r)&&r.status===404),25);
      const s=await tab.wait(playing,40);
      assert.equal(s.tag,'VIDEO');
      assert.equal(network().filter(manifest).length,1);
      return s;
    }
    await until(()=>network().some(r=>manifest(r)&&r.status===200),40);
    const state=await tab.wait(playing,70);
    assert.equal(state.tag,'HLS-VIDEO');
    if (mode==='fragmented-local') return state;
    await tab.evaluate(`document.querySelector('media-settings-menu-button')?.click()`);
    await tab.evaluate(`document.querySelector('media-rendition-menu')?.parentElement?.click()`);
    const items=`[...document.querySelector('media-rendition-menu').shadowRoot.querySelectorAll('media-chrome-menu-item,[role="menuitemradio"]')]`;
    await tab.wait(`${items}.length>1`,15);
    const level=await tab.evaluate(`(()=>{const options=${items}; const selected=options.find(o=>/\\d+p/.test(o.textContent)&&o.getAttribute('aria-checked')!=='true')??options.at(-1);
      selected.click();return selected.textContent.trim();})()`);
    const after=await tab.wait(`(()=>{const v=document.querySelector('hls-video');return v?.api?.manualLevel>=0 && v.api.manualLevel+1;})()`,20);
    await tab.screenshot('qualite');
    return {state,level,manual:after-1};
  }
  const state=await tab.wait(playing,65);
  if (state.tag==='HLS-VIDEO') {
    assert(network().some(r=>manifest(r)&&r.status===200), 'manifeste HLS absent');
    assert(network().some(r=>r.path.includes('seg_')&&r.status===200), 'segment HLS absent');
  }
  const first=network().findIndex(r=>r.path.endsWith('/video/playback')||r.path.endsWith('/original'));
  assert(first>=0,'direct non tenté');
  if (network().some(manifest)) assert(first<network().findIndex(manifest));
  return state;
}
try {
  await h.launch();
  if (!await h.start(400)) throw Error('worker');
  await until(async()=> (await h.status()).queues?.ready===true,240,600);
  log('Worker prêt');
  browser=await edge(exe,work);
  log('Edge',browser.version);
  page=await browser.tab();
  const account={email:'navigateur@vitrine.localhost',password:randomUUID()+'!aA9'};
  await page.go(base+'/auth/register');
  await setInput(page,'input[type=email]',account.email);
  await setInput(page,'input[type=password]',account.password);
  await setInput(page,'input[type=password]',account.password,1);
  await setInput(page,'input[autocomplete=name]','Photothèque');
  await page.click(el('button[type=submit]'));
  await page.wait("location.pathname==='/auth/login'");
  log('Inscription web');
  await setInput(page,'input[type=email]',account.email);
  await setInput(page,'input[type=password]',account.password);
  await page.click(el('button[type=submit]'));
  await page.wait("!location.pathname.startsWith('/auth/login')");
  ({accessToken:h.token}=await h.api('POST','/auth/login',account));
  log('Connexion web');
  for(let i=0;i<16 && await page.evaluate("location.pathname.startsWith('/auth/onboarding')");i++){
    await sleep(600);
    await page.evaluate("document.querySelector('.place-content-end button')?.click()");
  }
  const status=await h.status();
  console.log('Pile',status.phase,status.components.map(c=>[c.name,c.running]));
  const assets=await joinLibrary();
  const media=name=>assets[name].id;
  await check('Chronologie',async()=>{
    await page.go(base+'/photos');
    const count=await page.wait(`(()=>{const n=[...document.images].filter(i=>i.naturalWidth>0&&i.src.includes('/thumbnail')).length;return n>=3&&n;})()`,50);
    await page.screenshot('chronologie');
    return count;
  });
  await check('Envoi navigateur',async()=>{
    await page.click(`[...document.querySelectorAll('button')].find(b=>/upload|t.l.verser|importer/i.test([b.title,b.ariaLabel,b.innerText].join(' ')))`);
    await page.selectFile(join(corpus,'albums/text/craft-beer.jpg'));
    await until(async()=> (await h.api('POST','/search/metadata',{originalFileName:'craft-beer.jpg'})).assets.items.some(a=>a.originalFileName==='craft-beer.jpg'),60);
    assert(page.requests.some(r=>r.method==='POST' && r.path==='/api/assets' && r.status<300));
  });
  for (const name of ['faucon.jpg','lumix.RW2','telephone.heic']) {
    await check('Visionneuse '+name,async()=>{
      const id=media(name);
      await page.go(base+'/photos/'+id);
      const info=await page.wait(`(()=>{const image=[...document.images].find(i=>i.src.includes(${q(id)})&&i.naturalWidth>0&&i.getBoundingClientRect().width>450);
        return image&&[image.naturalWidth,image.naturalHeight];})()`,40);
      await page.screenshot(title(name));
      return info;
    });
  }
  await check('Recherche',async()=>{
    await page.go(base+'/photos');
    await setInput(page,'input[name=q]','faucon');
    await page.click("[...document.querySelectorAll('button')].find(el=>el.innerText.trim()==='File name')");
    await page.click("[...document.querySelectorAll('button')].find(el=>el.innerText.trim()==='Search')");
    await page.wait("location.pathname.startsWith('/search')");
    await page.wait(`[...document.images].some(i=>i.src.includes(${q(media('faucon.jpg'))})&&i.naturalWidth>0)`,25);
    await page.screenshot('recherche');
  });
  await check('Carte',async()=>{
    await page.go(base+'/map');
    await page.wait("!!document.querySelector('canvas.maplibregl-canvas')",45);
    if (!await until(()=>page.requests.some(r=>r.path.startsWith('/api/map/markers') && r.status===200),25)) throw Error('Aucun marqueur HTTP 200');
    await page.screenshot('carte');
  });
  for (const [name,mode] of [['avc.mp4','direct'],['hevc.mp4','automatic'],['avc.mp4','quality'],['fragmented.mp4',remote?'fallback':'fragmented-local']]) {
    await check('Vidéo '+name+' '+mode,()=>openVideo(page,base+'/photos/'+media(name),mode));
    await page.go(base+'/photos');
  }
  await check('Album anonyme',async()=>{
    const album=await h.api('POST','/albums',{albumName:'Voyage partagé',assetIds:[media('faucon.jpg'),media('avc.mp4')]});
    const share=await h.api('POST','/shared-links',{albumId:album.id,type:'ALBUM',allowDownload:false});
    // Libérer le décodeur et le processus de rendu avant d’ouvrir une seconde session.
    await page.close();
    guest=await browser.tab(true);
    const url=base+'/share/'+share.key;
    await guest.go(url);
    await guest.wait("document.body.innerText.includes('Voyage partagé')");
    await guest.wait(`[...document.images].some(i=>i.src.includes(${q(media('faucon.jpg'))})&&i.naturalWidth>0)`);
    await guest.screenshot('partage');
    return openVideo(guest,url+'/photos/'+media('avc.mp4'),'direct');
  });
} catch(error) {
  console.error(error.message.slice(0,240));
  failures.push({name:'préparation',reason:error.message.slice(0,160)});
  await page?.screenshot('erreur').catch(()=>{});
} finally {
  try {
    const report={remote,results,failures,pages:[page,guest].filter(Boolean).map(t=>t.report())};
    writeFileSync(join(work,'rapport.json'),JSON.stringify(report,null,2));
    for (const tab of [guest,page]) if (tab) await tab.close().catch(()=>{});
    await browser?.close();
    if(h.host) await h.quit();
  } finally {
    if(mounted) subst('detach');
  }
}
process.exitCode=failures.length?1:0;
