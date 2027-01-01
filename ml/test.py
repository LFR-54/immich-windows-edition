"""Offline integration benchmark with real models, Immich test-assets and a private Windows Job."""
import argparse
import ctypes as c
import http.client
import json
import math
import os
import socket
import statistics
import subprocess
import sys
import time
import _winapi as win
from contextlib import contextmanager
from ctypes import wintypes as w
from pathlib import Path

MIB = 1024**2
kernel = c.WinDLL("kernel32", use_last_error=True)
word = c.c_size_t


class Limits(c.Structure):
    _fields_ = [
        ("time", c.c_int64 * 2), ("flags", w.DWORD), ("workset", word * 2),
        ("active", w.DWORD), ("affinity", word), ("priority", w.DWORD), ("scheduling", w.DWORD),
        ("io", c.c_uint64 * 6), ("process_limit", word), ("job_limit", word),
        ("peak_process", word), ("peak_job", word),
    ]


class Memory(c.Structure):
    _fields_ = [
        ("size", w.DWORD), ("faults", w.DWORD), ("peak", word), ("rss", word),
        ("pool", word * 4), ("pagefile", word * 2), ("private", word),
    ]


def api(name, result, *params):
    fn = getattr(kernel, name)
    fn.restype = result
    fn.argtypes = params

    def checked(*args):
        value = fn(*args)
        if not value:
            raise c.WinError(c.get_last_error())
        return value

    return checked


create = api("CreateJobObjectW", w.HANDLE, c.c_void_p, w.LPCWSTR)
assign = api("AssignProcessToJobObject", w.BOOL, w.HANDLE, w.HANDLE)
configure = api("SetInformationJobObject", w.BOOL, w.HANDLE, c.c_int, c.c_void_p, w.DWORD)
query = api("QueryInformationJobObject", w.BOOL, w.HANDLE, c.c_int, c.c_void_p, w.DWORD, c.c_void_p)
memory = api("K32GetProcessMemoryInfo", w.BOOL, w.HANDLE, c.c_void_p, w.DWORD)
kernel.ResumeThread.argtypes = [w.HANDLE]
kernel.ResumeThread.restype = w.DWORD


@contextmanager
def worker(port, models):
    job = create(None, None)
    process = None
    try:
        # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY
        limits = Limits()
        limits.flags = 0x2000 | 0x200
        limits.job_limit = 1500 * MIB
        configure(job, 9, c.byref(limits), c.sizeof(limits))
        cap = (w.DWORD * 2)(5, 2500)  # ENABLE | HARD_CAP, in 1/100 percent
        configure(job, 15, cap, c.sizeof(cap))
        directory = Path(sys.executable).parent.parent
        env = {k: os.environ[k] for k in ("SystemRoot", "USERPROFILE", "TEMP", "TMP", "WINDIR", "COMSPEC")}
        env.update(
            PATH=str(Path(env["SystemRoot"]) / "System32"), NO_COLOR="1", IMMICH_HOST="127.0.0.1",
            IMMICH_PORT=str(port), MACHINE_LEARNING_WORKERS="1",
            MACHINE_LEARNING_CACHE_FOLDER=str(models), VITRINE_ML_OFFLINE="1",
        )
        flags = 4 | subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS
        args = subprocess.list2cmdline([sys.executable, "-I", "start.py"])
        process, thread, pid, _ = win.CreateProcess(
            sys.executable, args, None, None, False, flags, env, str(directory), subprocess.STARTUPINFO()
        )
        try:
            assign(job, process)
            if kernel.ResumeThread(thread) == 0xFFFFFFFF:
                raise c.WinError(c.get_last_error())
        except BaseException:
            win.TerminateProcess(process, 1)
            raise
        finally:
            win.CloseHandle(thread)
        yield job, process
    finally:
        win.CloseHandle(job)
        if process is not None:
            ended = win.WaitForSingleObject(process, 6000) == 0
            win.CloseHandle(process)
            if not ended:
                raise TimeoutError("ML process still alive")
            print("Job closed, ML process stopped", flush=True)


def post_data(entries, payload):
    boundary = "immich-predict-" + os.urandom(16).hex()
    prefix = f'--{boundary}\r\nContent-Disposition: form-data; name="'
    part = 'image"; filename="img.jpg"\r\nContent-Type: image/jpeg' if payload else 'text"'
    head = prefix + 'entries"\r\n\r\n' + json.dumps(entries) + '\r\n' + prefix + part + '\r\n\r\n'
    return (
        head.encode() + (payload or "un sapin dans la forêt".encode()) + f"\r\n--{boundary}--\r\n".encode(),
        {"Content-Type": "multipart/form-data; boundary=" + boundary},
    )


def main(assets, models):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]

    def request(method, url, *args):
        conn = http.client.HTTPConnection("127.0.0.1", port, timeout=100)
        try:
            conn.request(method, url, *args)
            response = conn.getresponse()
            body = response.read()
            if response.status != 200:
                raise RuntimeError(f"{url} returned {response.status}")
            return body
        finally:
            conn.close()

    clip = {"modelName": "ViT-B-16-SigLIP2__webli"}
    ocr = "PP-OCRv5_mobile"
    tasks = {
        "visual": {"clip": {"visual": clip}},
        "faces": {"facial-recognition": {k: {"modelName": "buffalo_l"} for k in ("detection", "recognition")}},
        "ocr": {"ocr": {
            "detection": {"modelName": ocr, "options": {"minScore": 0.5, "maxResolution": 736}},
            "recognition": {"modelName": ocr, "options": {"minScore": 0.8}},
        }},
        "text": {"clip": {"textual": {**clip, "options": {"language": "fr"}}}},
    }
    portrait = (assets / "metadata/faces/portrait.jpg").read_bytes()
    samples = {
        "visual": (assets / "albums/nature/silver_fir.jpg").read_bytes(), "faces": portrait,
        "ocr": (assets / "albums/text/craft-beer.jpg").read_bytes(), "text": None,
    }

    def predict(key, payload):
        data = json.loads(request("POST", "/predict", *post_data(tasks[key], payload)))
        if key in ("visual", "text"):
            values = json.loads(data["clip"])
            assert len(values) == 768 and abs(math.hypot(*values) - 1) < 0.001
        if key == "faces":
            assert len(data["facial-recognition"]) >= 1
        if key == "ocr" and payload != portrait:
            assert any("SEASONAL" in value for value in data["ocr"]["text"])

    started = time.monotonic()
    with worker(port, models) as (job, process):
        def report(label, seconds):
            mem = Memory()
            mem.size = c.sizeof(mem)
            memory(process, c.byref(mem), mem.size)
            limits = Limits()
            query(job, 9, c.byref(limits), c.sizeof(limits), None)
            print(f"{label:15} {seconds:.3f}s  private {mem.private/MIB:.1f}  "
                  f"RSS {mem.rss/MIB:.1f}  job peak {limits.peak_job/MIB:.1f} MiB", flush=True)

        while time.monotonic() - started < 180 and win.GetExitCodeProcess(process) == 259:
            try:
                if request("GET", "/ping") == b"pong":
                    break
            except OSError:
                pass
            time.sleep(0.1)
        else:
            raise RuntimeError("ML did not become ready")
        report("startup", time.monotonic() - started)
        for key, payload in samples.items():
            durations = []
            for index in range(4):
                begin = time.monotonic()
                predict(key, payload)
                durations.append(time.monotonic() - begin)
                if index == 0:
                    report(key + " cold", durations[0])
            report(key + " median", statistics.median(durations[1:]))
        for repeat in range(4):
            if repeat:
                predict("text", None)
            for cycle in ("switch", "warm"):
                begin = time.monotonic()
                for key in ("visual", "faces", "ocr"):
                    predict(key, portrait)
                report(f"photo {repeat} {cycle}", time.monotonic() - begin)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("assets", type=Path)
    parser.add_argument("models", type=Path)
    args = parser.parse_args()
    main(args.assets.resolve(), args.models.resolve())
