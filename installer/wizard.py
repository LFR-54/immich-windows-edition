"""Exercise TrialBuild on a private, never displayed desktop. Standard library only."""
import ctypes as c
from ctypes import wintypes as w
from pathlib import Path
import os, struct, subprocess, sys, time, uuid, zlib

mode, filename, work, data = sys.argv[1:5]
folder = Path(work).resolve()
filename = Path(filename).resolve()
assert mode in ('remove','light','dark','update','refusal','interactive')
assert folder in filename.parents and folder in Path(data).resolve().parents
if mode == 'remove':
    assert filename.name.startswith('unins') and filename.parent.name == 'setup'
else:
    assert 'Essai-' in filename.name
user, kernel, gdi = [c.WinDLL(name, use_last_error=True) for name in ('user32','kernel32','gdi32')]
def fn(lib, name, result, *args):
    f = getattr(lib, name)
    f.restype, f.argtypes = result, args
    return f
H, I, D, P, S, B = w.HANDLE, c.c_int, w.DWORD, c.c_void_p, w.LPCWSTR, w.BOOL
class Startup(c.Structure):
    _fields_ = [('size', D), ('reserved', S), ('desktop', S), ('title', S), ('values', D*8),
        ('show', w.WORD), ('length', w.WORD), ('res2', P), ('handles', H*3)]
class Info(c.Structure):
    _fields_ = [('process', H), ('thread', H), ('pid', D), ('tid', D)]
def checked(ok):
    if not ok: raise c.WinError(c.get_last_error())
    return ok
desktop = 'IweTest-' + uuid.uuid4().hex
desk = checked(fn(user,'CreateDesktopW',H,S,P,P,D,D,P)(desktop,None,None,0,0x1ff,None))
checked(fn(user,'SetThreadDesktop',B,H)(desk))
capture = folder / 'captures' / mode
capture.mkdir(parents=True,exist_ok=True)
args = [str(filename), '/SP-', '/LANG=fr','/NORESTART','/LOG='+str(capture/'wizard.log')]
if mode in ('update', 'refusal', 'interactive'):
    assert os.environ['VITRINE_TRIAL_APP'] == str(folder / 'Essai été' / 'Programme')
    args = [str(filename), '/SP-', '/NORESTART', '/LOG='+str(capture/'wizard.log')]
    if mode != 'interactive': args.insert(1, '/SILENT')
elif mode != 'remove':
    args.extend(['/DIR='+str(folder / ('Assistant '+mode) / 'Programme'), '/DATA='+data])
si = Startup()
si.size = c.sizeof(si)
si.desktop = desktop
pi = Info()
checked(fn(kernel,'CreateProcessW',B,S,P,P,P,B,D,P,S,P,P)(str(filename), c.create_unicode_buffer(subprocess.list2cmdline(args)),
    None,None,False,0x4000,None,str(folder),c.byref(si),c.byref(pi)))
close = fn(kernel,'CloseHandle', B,H)
close(pi.thread)
callback = c.WINFUNCTYPE(B,H,P)
visible = fn(user,'IsWindowVisible',B,H)
enabled = fn(user,'IsWindowEnabled',B,H)
post = fn(user,'PostMessageW',B,H,I,c.c_size_t,c.c_size_t)
wait = fn(kernel,'WaitForSingleObject',D,H,D)
def windows(parent=None):
    out=[]
    @callback
    def add(h,arg):
        if visible(h):out.append(h)
        return True
    if parent:fn(user,'EnumChildWindows',B,H,callback,P)(parent,add,None)
    else:fn(user,'EnumDesktopWindows',B,H,callback,P)(desk,add,None)
    return out
def window_text(h):
    value=c.create_unicode_buffer(2048)
    fn(user,'SendMessageTimeoutW',c.c_ssize_t,H,I,c.c_size_t,P,I,I,P)(h,13,len(value),value,2,500,None)
    return value.value.replace('&','').strip()
def classname(h):
    value=c.create_unicode_buffer(256)
    fn(user,'GetClassNameW',I,H,P,I)(h,value,256)
    return value.value
def chunk(name, data):
    return struct.pack('>I',len(data))+name+data+struct.pack('>I',zlib.crc32(name+data))
def snap(hwnd, name):
    rect=w.RECT()
    checked(fn(user,'GetWindowRect',B,H,P)(hwnd,c.byref(rect)))
    width,height=rect.right-rect.left,rect.bottom-rect.top
    if width<=0 or height<=0:return
    dc=checked(fn(user,'GetWindowDC',H,H)(hwnd))
    mem=checked(fn(gdi,'CreateCompatibleDC',H,H)(dc))
    bmp=checked(fn(gdi,'CreateCompatibleBitmap',H,H,I,I)(dc,width,height))
    select=fn(gdi,'SelectObject',H,H,H)
    previous=select(mem,bmp)
    try:
        checked(fn(user,'PrintWindow',B,H,H,I)(hwnd,mem,2))
        select(mem,previous)
        header=c.create_string_buffer(struct.pack('<IiiHHIIiiII',40,width,-height,1,32,0,0,0,0,0,0))
        raw=c.create_string_buffer(width*height*4)
        checked(fn(gdi,'GetDIBits',I,H,H,I,I,P,P,I)(mem,bmp,0,height,raw,header,0))
        rgba=bytearray(raw.raw)
        b=rgba[0::4]
        rgba[0::4]=rgba[2::4]
        rgba[2::4]=b
        rgba[3::4]=b'\xff'*(width*height)
        rows=b''.join(b'\0'+rgba[i:i+4*width] for i in range(0,len(rgba),4*width))
        png=b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',width,height,8,6,0,0,0))
        (capture/(name+'.png')).write_bytes(png+chunk(b'IDAT',zlib.compress(rows,2))+chunk(b'IEND',b''))
    finally:
        fn(gdi,'DeleteObject',B,H)(bmp)
        fn(gdi,'DeleteDC',B,H)(mem)
        fn(user,'ReleaseDC',I,H,H)(hwnd,dc)
seen=set()
clicked=set()
deadline=time.monotonic()+540
try:
    while True:
        if wait(pi.process,150) != 258:
            # Inno's first process exits before _unins.tmp displays its final dialog.
            if mode != 'remove' or 'finished' in clicked or 'delete' not in clicked:
                break
            deadline = min(deadline, time.monotonic() + 60)
            time.sleep(.15)
        if time.monotonic()>deadline:raise TimeoutError('assistant')
        for h in windows():
            cls=classname(h)
            if cls not in ('TWizardForm','TUninstallProgressForm','#32770','TSetupForm','TMessageForm','TTaskDialogForm'):continue
            children=windows(h)
            buttons=[(t,window_text(t)) for t in children if 'button' in classname(t).lower()]
            labels=[window_text(t) for t in children if classname(t) in ('Static','TNewStaticText','TNewCheckBox','Button','TRadioButton','TNewRadioButton')]
            text=' '.join(labels)
            low=text.lower()
            if mode in ('update', 'refusal'):
                if cls == 'TWizardForm': continue
                ok = next((x for x,t in buttons if t.lower() == 'ok'), None)
                if ok:
                    snap(h, 'message')
                    print(mode, 'message', ascii(low)[:300], flush=True)
                    post(ok, 245, 0, 0)
                    # Un installateur d'avant la 4.0.1.6 ne sait pas lire ce numéro : il refuse aussi, sans dire pourquoi.
                    reason = 'impossible de vérifier' if '-4.0.1-' in filename.name else 'plus récente'
                    assert mode == 'refusal' and reason in low, low
                    seen.add('refused')
                continue
            if mode=='remove':
                if cls=='TUninstallProgressForm':continue
                if 'delete' in clicked:
                    ok=next((x for x,t in buttons if t.lower()=='ok'),None)
                    if ok:
                        pid = D()
                        checked(fn(user, 'GetWindowThreadProcessId', D, H, P)(h, c.byref(pid)))
                        helper = checked(fn(kernel, 'OpenProcess', H, D, B, D)(0x100000, False, pid.value))
                        try:
                            snap(h, 'finished')
                            checked(post(ok, 245, 0, 0))
                            if wait(helper, 45000) != 0:
                                raise TimeoutError('uninstall helper still running')
                            clicked.add('finished')
                            print('uninstall dialog closed, process exited', pid.value, flush=True)
                        finally:
                            close(helper)
                        continue
                key='delete' if 'irréversible' in low or 'cannot be undone' in low else 'data' if 'sauvegardes locales' in low or 'local backups' in low else 'confirm'
                if key=='delete':assert data.lower() in low and 'data' in clicked
                if key not in clicked:
                    yes=next((x for x,t in buttons if t.lower() in ('oui','yes')),None)
                    if yes:
                        snap(h,key)
                        print('dialog',key,flush=True)
                        clicked.add(key)
                        post(yes,245,0,0)
                continue
            if cls!='TWizardForm':continue
            log = capture/'wizard.log'
            tail=b''
            if log.exists() and '4-installation' not in seen:
                with log.open('rb') as stream:
                    stream.seek(max(0,log.stat().st_size-2048))
                    tail=stream.read(2048)
            if b'PrepareToInstall failed:' in tail:
                snap(h,'erreur')
                post(h,16,0,0)
                wait(pi.process,10000)
                raise RuntimeError('PrepareToInstall failed')
            if 'accepte' in low or 'agreement' in low: key='1-licence'
            elif 'photothèque' in low or 'dossier des données' in low: key='2-dossiers'
            elif any(classname(t).lower().endswith('checklistbox') for t in children):key='3-options'
            elif any(t.lower() in ('terminer','finish') for _,t in buttons):key='5-fin'
            elif any('progressbar' in classname(t).lower() for t in children):key='4-installation'
            else: key='autre'
            if key not in seen:
                time.sleep(.28)
                snap(h,key)
                print(key,cls,ascii([t for _,t in buttons])[:140],flush=True)
                seen.add(key)
            if key=='1-licence':
                accept=next((x for x,t in buttons if 'accepte' in t.lower() and 'pas' not in t.lower()),None)
                if accept:post(accept,245,0,0)
            if key in clicked:continue
            for button,t in buttons:
                if enabled(button) and t.strip(' >').lower() in ('suivant','installer','terminer','next','install','finish'):
                    clicked.add(key)
                    post(button,245,0,0)
                    time.sleep(.4)
                    break
    rc=D()
    checked(fn(kernel,'GetExitCodeProcess',B,H,P)(pi.process,c.byref(rc)))
    if mode=='refusal':
        assert rc.value != 0 and 'refused' in seen, (rc.value,seen)
    else:
        assert rc.value==0,rc.value
    if mode in ('update','refusal','interactive'):
        assert b'Trial language=fr tasks=' in (capture/'wizard.log').read_bytes()
    if mode=='remove':assert {'data','delete','finished'}<=clicked, clicked
    elif mode in ('light','dark','interactive'):
        assert all(any(x.startswith(str(i)) for x in seen) for i in range(1,6)),seen
finally:
    close(pi.process)
    fn(user,'CloseDesktop',B,H)(desk)
