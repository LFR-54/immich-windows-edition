"""Evicts files from the Windows cache, as after a restart of the computer.

Usage: python -I -S -B cold.py <folder>...
Opening a file without buffering makes its pages leave the cache, as long as nobody else uses it. The antivirus
remembers its scans: only a real restart shows what they cost.
Prints in JSON the number of files handled, then the reading speed of the largest one, before and after, in MiB/s.
"""

import ctypes
import json
import os
import sys
import time
from concurrent.futures import ThreadPoolExecutor

kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
kernel32.CreateFileW.restype = ctypes.c_void_p
kernel32.CreateFileW.argtypes = [ctypes.c_wchar_p, *[ctypes.c_uint32] * 2, ctypes.c_void_p, *[ctypes.c_uint32] * 2, ctypes.c_void_p]
kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
READ, SHARE_ALL, EXISTING, NO_BUFFERING = 0x80000000, 7, 3, 0x20000000
INVALID = ctypes.c_void_p(-1).value


def files(folder):
    for path, _, names in os.walk(os.path.realpath(folder)):
        yield from (os.path.join(path, name) for name in names)


def evict(path):
    handle = kernel32.CreateFileW("\\\\?\\" + path.removeprefix("\\\\?\\"), READ, SHARE_ALL, None, EXISTING, NO_BUFFERING, None)
    if handle == INVALID:
        return False
    kernel32.CloseHandle(handle)
    return True


def speed(path):
    size, start = 0, time.perf_counter()
    with open(path, "rb", buffering=0) as file:
        while block := file.read(1 << 20):
            size += len(block)
    return round(size / (1 << 20) / (time.perf_counter() - start))


everything = [path for folder in sys.argv[1:] for path in files(folder)]
largest = max(everything, key=os.path.getsize)
speed(largest)
warm = speed(largest)
evict(largest)
cold = speed(largest)
with ThreadPoolExecutor(8) as pool:
    done = sum(pool.map(evict, everything, chunksize=64))
print(json.dumps({"files": len(everything), "evicted": done, "warm": warm, "cold": cold}))
