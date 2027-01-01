// node ai-crashes.mjs <program> <new data> <test-assets> <local models> [path of bench.mjs]
// Two stops of the only Python started by this instance. The next requests go through the relay of the host.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync, symlinkSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const [root, data, assets, models, helpers] = process.argv.slice(2);
const { Bench, until, sleep } = await import(helpers ? pathToFileURL(resolve(helpers)).href : './bench.mjs');
const h = await Bench.create(root, data, { ml: { enabled: true, idleMinutes: 5 }, limits: { cpuPercent: 50 } });
symlinkSync(resolve(models), join(data, 'models'), 'junction');
const { current } = JSON.parse(readFileSync(join(root, 'install.json'), 'utf8'));
const py = join(root, 'versions', current, 'ml/python/python.exe');
const children = () => h.tree().filter(item => item.name === 'python.exe' && item.parent === h.host.pid &&
  /(?:^|\s)"?start\.py"?(?:\s|$)/.test(item.command));
const guard = String.raw`
import ctypes as c,ctypes.wintypes as wt,os,subprocess,sys
pid,host=map(int,sys.argv[1:3])
k=c.WinDLL('kernel32',use_last_error=True)
k.OpenProcess.restype=wt.HANDLE
k.OpenProcess.argtypes=[wt.DWORD,wt.BOOL,wt.DWORD]
k.CloseHandle.argtypes=[wt.HANDLE]
k.IsProcessInJob.argtypes=[wt.HANDLE,wt.HANDLE,c.POINTER(wt.BOOL)]
k.QueryFullProcessImageNameW.argtypes=[wt.HANDLE,wt.DWORD,wt.LPWSTR,c.POINTER(wt.DWORD)]
k.WaitForSingleObject.argtypes=[wt.HANDLE,wt.DWORD]
q=c.WinDLL('ntdll').NtQueryInformationProcess
q.argtypes=[wt.HANDLE,wt.DWORD,c.c_void_p,wt.DWORD,c.c_void_p]
p=k.OpenProcess(0x100000|0x1000,False,pid)
if not p:raise c.WinError(c.get_last_error())
try:
 size=wt.DWORD(32768)
 path=c.create_unicode_buffer(size.value)
 info=(c.c_size_t*6)()
 member=wt.BOOL()
 if (not k.IsProcessInJob(p,None,c.byref(member)) or not member.value
     or not k.QueryFullProcessImageNameW(p,0,path,c.byref(size)) or not os.path.samefile(path.value,sys.executable)
     or q(p,0,info,c.sizeof(info),None)!=0 or info[4]!=pid or info[5]!=host
     or k.WaitForSingleObject(p,0)!=258):
  raise RuntimeError("Python does not belong to this test host")
 # Keep the process handle open until taskkill has returned. No tree, name or wildcard.
 subprocess.run([os.path.join(os.environ['SystemRoot'],'System32','taskkill.exe'),'/F','/PID',str(pid)],
    check=True,capture_output=True,creationflags=0x08000000)
 if k.WaitForSingleObject(p,5000)!=0:raise RuntimeError('Python did not terminate')
finally:
 k.CloseHandle(p)
`;
const idle = async () => {
  const { queues } = await h.status();
  return queues?.ready && !queues.active && !queues.waiting && !queues.delayed;
};
async function stopPython() {
  assert(await until(idle, 90, 500));
  await sleep(5500);
  assert(await idle(), 'Queue active before the cut');
  const list = children();
  assert.equal(list.length, 1, 'Exactly one Python child of the launcher expected');
  const [{ id, born }] = list;
  assert.equal(children().find(item => item.id === id)?.born, born);
  assert((await h.status()).components.some(item => item.name === 'ml' && item.running));
  execFileSync(py, ['-I', '-B', '-S', '-c', guard, String(id), String(h.host.pid)], { windowsHide: true });
  assert(!children().some(item => item.id === id));
  return performance.now();
}
async function search(query) {
  const res = await fetch('http://127.0.0.1:' + h.port + '/api/search/smart', {
    method: 'POST', headers: { authorization: 'Bearer ' + h.token, 'content-type': 'application/json' },
    body: JSON.stringify({ query }), signal: AbortSignal.timeout(145000),
  });
  assert.equal(res.status, 200);
  return (await res.json()).assets.items.map(asset => asset.id);
}
try {
  await h.launch();
  assert(await h.start(180));
  assert(await until(async () => (await h.status()).queues?.ready === true, 180, 400));
  await h.admin();
  const id = await h.upload(join(assets, 'albums/nature/prairie_falcon.jpg'));
  assert(await until(() => h.thumbnail(id), 120));
  assert(await until(async () => (await search('un faucon dans la nature')).includes(id), 120, 1500));
  const baseline = (await h.status()).queues.failed;
  assert.equal(baseline, 0);
  for (const [n, wait, query] of [[1, 5, 'un grand oiseau sur une branche'], [2, 60, 'un oiseau de proie avec des ailes']]) {
    const start = await stopPython();
    console.log('Crash', n, 'confirmed');
    const result = search(query).then(ids => ({ ids, seconds: (performance.now() - start) / 1000 }), error => ({ error }));
    const item = n === 2 ? await h.upload(join(assets, 'albums/text/craft-beer.jpg')) : undefined;
    let problem = false, inProgress = false;
    const ready = await until(async () => {
      const state = await h.status();
      problem ||= Boolean(state.mlProblem);
      inProgress ||= state.queues.active > 0 || state.queues.waiting > 0;
      assert.equal(state.queues.failed, baseline);
      return children().length === 1;
    }, wait + 45, 600);
    const seconds = (performance.now() - start) / 1000;
    console.log({ n, seconds, problem, inProgress });
    assert(ready && seconds >= wait - 1.5 && seconds < wait + 30);
    assert.equal(problem, n === 2);
    const response = await result;
    if (response.error) throw response.error;
    assert(response.ids.includes(id));
    assert(response.seconds >= wait - 1.5);
    console.log('Waiting request served', response.seconds.toFixed(1), 's');
    if (item) {
      assert(inProgress);
      assert(await until(async () => {
        const { assets } = await h.api('POST', '/search/metadata', { ocr: 'beer' });
        return assets.items.some(asset => asset.id === item);
      }, 120, 1000), 'OCR of the second media');
    }
    assert(await until(idle, 90, 500));
    assert.equal((await h.status()).queues.failed, baseline);
  }
  console.log('Two restarts, requests served, OCR finished and failed counter unchanged');
} finally {
  if (h.host) await h.quit();
}
