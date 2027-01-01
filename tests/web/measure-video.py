"""Windows x64. Compare private peak commit for FFmpeg alone on a local HEVC sample."""
from pathlib import Path
import ctypes as c
from ctypes import wintypes as w
import json
import re
import subprocess as sp
import sys
import time

ffmpeg, source, output = map(Path, sys.argv[1:4])
output.mkdir(parents=True, exist_ok=False)
flags = sp.CREATE_NO_WINDOW | sp.BELOW_NORMAL_PRIORITY_CLASS
probe = sp.check_output([ffmpeg.with_name("ffprobe.exe"), "-v", "error", "-select_streams", "v:0",
                         "-show_entries", "stream=codec_name,profile,width,height,pix_fmt,has_b_frames,refs,r_frame_rate",
                         "-of", "json", source], creationflags=flags, timeout=180)
stream = json.loads(probe)["streams"][0]
print(stream, flush=True)
assert stream["codec_name"] == "hevc"

class Counters(c.Structure):
    _fields_ = [("size", w.DWORD), ("faults", w.DWORD)] + [(s, c.c_size_t) for s in (
        "peak_ws", "ws", "peak_pool", "pool", "peak_nonpaged", "nonpaged", "commit", "peak_commit", "private")]

def measure(label, extra):
    start = time.perf_counter()
    # Identical software decoder, filter, pixel format and number of output frames.
    cmd = [ffmpeg, "-nostdin", "-nostats", "-hide_banner", "-loglevel", "verbose", "-debug_ts",
           *extra, "-i", source, "-map", "0:v:0", "-an", "-frames:v", "90",
           "-vf", "scale=-2:720,format=yuv420p", "-c:v", "rawvideo", "-threads:v", "1",
           "-f", "hash", "-hash", "sha256", "-"]
    path = output / (label + ".log")
    with path.open("wb") as file, sp.Popen(cmd, creationflags=flags, stderr=file, stdout=sp.PIPE) as p:
        try:
            digest, _ = p.communicate(timeout=300)
        except sp.TimeoutExpired:
            p.kill()
            p.wait()
            raise
        counters = Counters()
        counters.size = c.sizeof(counters)
        if not c.windll.psapi.GetProcessMemoryInfo(w.HANDLE(p._handle), c.byref(counters), counters.size):
            raise c.WinError()
        if p.returncode:
            raise RuntimeError(f"{label} exited with {p.returncode}. See {path}")
    trace = path.read_text(encoding="utf-8", errors="replace")
    sent = decoded = backlog = 0
    for line in trace.splitlines():
        if "demuxer+ffmpeg -> " in line and "type:video" in line:
            sent += 1
        elif "decoder -> " in line and ("[vist#" in line or "type:video" in line):
            decoded += 1
        backlog = max(backlog, sent - decoded)
    print(label, "peak_private_MiB", round(counters.peak_commit / 2**20, 1),
          "peak_working_set_MiB", round(counters.peak_ws / 2**20, 1),
          "s", round(time.perf_counter() - start, 2), "packets", sent, "frames", decoded,
          "peak_packets_minus_frames", backlog if sent and decoded else None, digest.strip().decode("ascii"), flush=True)
    assert re.fullmatch(rb"SHA256=[0-9a-f]{64}", digest.strip())
    return digest

baseline = measure("auto", [])
limited = measure("single", ["-filter_threads", "1", "-threads:v", "1"])
assert baseline == limited, "pixels differ"
