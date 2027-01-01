// Isolated Edge DevTools connection. No extension, Playwright, existing tab or user profile.
import { createServer } from 'node:net';
import { spawn } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { randomUUID } from 'node:crypto';

export async function until(fn, seconds = 30, interval = 200) {
  const end = Date.now() + seconds * 1000;
  let error;
  while (Date.now() < end) {
    try { const result = await fn(); if (result) return result; } catch (e) { error = e; }
    await sleep(interval);
  }
  throw error ?? Error('Délai dépassé');
}
export async function edge(exe, folder, { largeFiles = false, locale = 'en-US' } = {}) {
  const profile = resolve(folder, 'edge-' + randomUUID());
  mkdirSync(profile);
  // Pour éviter toute interception du corps des envois volumineux, fermer
  // toute connexion hors bouclage sur un proxy local sans lecture ni retransmission.
  let reject;
  if (largeFiles) {
    reject = createServer(socket => socket.destroy());
    await new Promise((ok, fail) => reject.once('error', fail).listen(0, '127.0.0.1', ok));
    reject.unref();
  }
  const child = spawn(exe, [
    '--headless=new','--no-first-run','--no-default-browser-check','--disable-sync',
    '--disable-extensions','--disable-background-networking','--disable-component-update',
    '--disable-breakpad','--disable-crash-reporter','--disable-default-apps','--disable-domain-reliability',
    '--disable-features=msEdgeFirstRunExperience,msEdgeWelcomePage,Translate,MediaRouter,OptimizationHints',
    '--host-resolver-rules=MAP * ~NOTFOUND, EXCLUDE 127.0.0.1, EXCLUDE localhost',
    reject ? '--proxy-server=http://127.0.0.1:' + reject.address().port : '--no-proxy-server',
    '--autoplay-policy=no-user-gesture-required','--lang='+locale,
    '--remote-debugging-address=127.0.0.1','--remote-debugging-port=0',
    '--window-size=1280,840','--renderer-process-limit=2','--user-data-dir='+profile,'about:blank'
  ], { windowsHide: true, stdio: ['ignore','ignore','pipe'] });
  child.once('close', () => reject?.close());
  const errors = [];
  child.stderr.on('data', data => { if (errors.length < 20) errors.push(data.toString().slice(-300)); });
  const exited = new Promise((ok,fail) => { child.on('exit',ok); child.on('error',fail); });
  let ws;
  try {
    const [port,path] = await until(() => {
      if (child.exitCode != null) throw Error('Edge a quitté');
      const [port,path] = readFileSync(join(profile,'DevToolsActivePort'),'utf8').trim().split(/\r?\n/);
      if (/^\d+$/.test(port) && path?.startsWith('/devtools/browser/')) return [port,path];
    },150);
    ws = new WebSocket('ws://127.0.0.1:'+port+path);
    await new Promise((ok,fail) => { ws.onopen = ok; ws.onerror = fail; });
  } catch (e) {
    child.kill(); throw e;
  }
  const pending = new Map(), sessions = new Map();
  let next = 0;
  ws.onmessage = ({ data }) => {
    const { id, result, error, sessionId, method, params } = JSON.parse(data);
    if (!id) { sessions.get(sessionId)?.(method,params); return; }
    const p = pending.get(id);
    if (!p) return;
    clearTimeout(p.timer); pending.delete(id);
    if (error) p.fail(Error(p.method+' '+error.message));
    else p.ok(result);
  };
  ws.onclose = () => {
    for (const p of pending.values()) { clearTimeout(p.timer); p.fail(Error('CDP déconnecté')); }
    pending.clear();
  };
  const call = (method,params={},sessionId) => new Promise((ok,fail) => {
    const id = ++next;
    const timer = setTimeout(() => { pending.delete(id); fail(Error('CDP timeout '+method)); },40000);
    pending.set(id,{ ok,fail,method,timer });
    if (ws.readyState !== WebSocket.OPEN) {
      clearTimeout(timer);
      pending.delete(id);
      return fail(Error('CDP déconnecté'));
    }
    ws.send(JSON.stringify({ id, method, params, sessionId }));
  });
  async function tab(privateContext = false) {
    const context = privateContext ? await call('Target.createBrowserContext') : {};
    const { targetId } = await call('Target.createTarget',{ url: 'about:blank', ...context });
    const { sessionId } = await call('Target.attachToTarget',{ targetId, flatten:true });
    const send = (method,params) => call(method,params,sessionId);
    const requests = [], consoleErrors = [], failures = [], blocked = new Set(), inFlight = new Map();
    const clean = url => {
      try { const u = new URL(url); return u.pathname.replace(/\/share\/[^/]+/,'/share/[key]'); }
      catch { return '[unknown]'; }
    };
    let chooser;
    sessions.set(sessionId,(method,p) => {
      if (method === 'Page.fileChooserOpened') chooser = p.backendNodeId;
      if (method === 'Fetch.requestPaused') {
        const url = new URL(p.request.url);
        const permitted = url.hostname === '127.0.0.1' || ['data:','blob:','about:'].includes(url.protocol);
        if (!permitted) blocked.add(url.hostname);
        send(permitted ? 'Fetch.continueRequest' : 'Fetch.failRequest', { requestId:p.requestId,
          ...(!permitted && { errorReason:'BlockedByClient' }) }).catch(() => {});
      }
      if (method === 'Network.requestWillBeSent' || method === 'Network.webSocketCreated') {
        const url = new URL(p.request?.url ?? p.url);
        if (['http:', 'https:', 'ws:', 'wss:'].includes(url.protocol) && url.hostname !== '127.0.0.1') blocked.add(url.hostname);
      }
      if (method === 'Network.requestWillBeSent') {
        const req = { path:clean(p.request.url), method:p.request.method, status:null };
        requests.push(req); inFlight.set(p.requestId,req);
      }
      if (method === 'Network.responseReceived') {
        const req = inFlight.get(p.requestId);
        if (req) req.status = p.response.status;
        if (p.response.status >= 400) failures.push({ path:clean(p.response.url),status:p.response.status });
      }
      if (method === 'Network.loadingFailed') failures.push({path:inFlight.get(p.requestId)?.path,error:p.errorText,canceled:p.canceled});
      if (method === 'Network.loadingFinished' || method === 'Network.loadingFailed') inFlight.delete(p.requestId);
      if (method === 'Log.entryAdded' && p.entry.level === 'error') {
        consoleErrors.push('error ' + p.entry.source + ' ' + p.entry.text);
      }
      if (method === 'Runtime.exceptionThrown') consoleErrors.push(p.exceptionDetails.exception?.description ?? p.exceptionDetails.text);
      if (method === 'Runtime.consoleAPICalled' && ['error','warning'].includes(p.type)) {
        consoleErrors.push(p.type+' '+p.args.map(x=>typeof x.value==='string'?x.value:x.description??x.type).join(' '));
      }
    });
    for (const domain of ['Page','Runtime','Network','DOM']) await send(domain+'.enable', domain === 'Network' ? { maxPostDataSize: 0 } : {});
    if (largeFiles) await send('Log.enable');
    else await send('Fetch.enable',{ patterns:[{ urlPattern:'http*' }] });
    await send('Page.setInterceptFileChooserDialog',{ enabled:true });
    await send('Emulation.setLocaleOverride',{ locale });
    await send('Network.setExtraHTTPHeaders',{ headers:{'Accept-Language':`${locale},${locale.split('-')[0]};q=0.9`} });
    const evaluate = async expression => {
      const result = await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true,userGesture:true});
      if (result.exceptionDetails) throw Error(result.exceptionDetails.exception?.description ?? result.exceptionDetails.text);
      return result.result.value;
    };
    const wait = (exp,seconds) => until(() => evaluate(exp),seconds);
    const go = async url => {
      if (new URL(url).hostname !== '127.0.0.1') throw Error('Bouclage obligatoire');
      const res = await send('Page.navigate',{url});
      if (res.errorText) throw Error(res.errorText);
      await wait('document.readyState!=="loading" && location.href!=="about:blank"');
      await sleep(350);
    };
    const screenshot = async name => {
      const { data } = await send('Page.captureScreenshot',{format:'png'});
      writeFileSync(join(folder,name+'.png'),Buffer.from(data,'base64'));
    };
    async function click(expression) {
      const pos = await wait(`(()=>{ const element=(${expression}); if(!element)return; element.scrollIntoView({block:'center'});
        const rect=element.getBoundingClientRect(); return rect.width && rect.height && {x:rect.x+rect.width/2,y:rect.y+rect.height/2}; })()`,12);
      for (const type of ['mouseMoved','mousePressed','mouseReleased']) await send('Input.dispatchMouseEvent',{ type,...pos,button:'left',clickCount:1 });
    }
    const selectFile = async path => {
      const backendNodeId = await until(() => chooser,15);
      await send('DOM.setFileInputFiles',{files:[resolve(path)],backendNodeId});
      chooser = undefined;
    };
    const report = () => ({failures,blocked:[...blocked],consoleErrors:consoleErrors.map(s=>s.replace(/https?:\/\/\S+/g,'[url]').replace(/(token|key|password)\S*/ig,'[redacted]').slice(0,420)),requests:requests.filter(r=>r.path.startsWith('/api/'))});
    return { go, alive: () => child.exitCode === null && ws.readyState === WebSocket.OPEN, evaluate, wait, send, click, selectFile, screenshot, requests, report, close:async()=>{
      if (!sessions.has(sessionId) || ws.readyState !== WebSocket.OPEN) return;
      await call('Target.closeTarget',{targetId});
      if (privateContext) await call('Target.disposeBrowserContext',context);
      sessions.delete(sessionId);
    }};
  }
  return { tab, version:(await call('Browser.getVersion')).product, close:async() => {
    await call('Browser.close').catch(()=>{});
    ws.close();
    if (await Promise.race([exited.then(()=>true),sleep(9000).then(()=>false)])===false) child.kill();
  }};
}
