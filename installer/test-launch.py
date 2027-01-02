"""Verify the policy of the trial host serving our private control pipe."""
import ctypes as c
from ctypes import wintypes as w
import msvcrt
from pathlib import Path
import re
import sys

instance, executable = sys.argv[1:]
if not re.fullmatch(r"(immich-windows-edition|vitrine)-[0-9a-f]{16}", instance):
    raise ValueError("Invalid trial instance")
kernel = c.WinDLL("kernel32", use_last_error=True)


def checked(name, result, *args):
    function = getattr(kernel, name)
    function.restype, function.argtypes = result, args

    def call(*values):
        value = function(*values)
        if not value:
            raise c.WinError(c.get_last_error())
        return value

    return call


server_pid = checked("GetNamedPipeServerProcessId", w.BOOL, w.HANDLE, c.POINTER(w.DWORD))
open_process = checked("OpenProcess", w.HANDLE, w.DWORD, w.BOOL, w.DWORD)
image = checked("QueryFullProcessImageNameW", w.BOOL, w.HANDLE, w.DWORD, w.LPWSTR, c.POINTER(w.DWORD))
query = checked("GetProcessMitigationPolicy", w.BOOL, w.HANDLE, c.c_int, c.c_void_p, c.c_size_t)
close = checked("CloseHandle", w.BOOL, w.HANDLE)
pid, flags = w.DWORD(), w.DWORD()
with open(r"\\.\pipe" + "\\" + instance, "r+b", buffering=0) as pipe:
    server_pid(msvcrt.get_osfhandle(pipe.fileno()), c.byref(pid))
    process = open_process(0x1000, False, pid.value)  # PROCESS_QUERY_LIMITED_INFORMATION
    try:
        path = c.create_unicode_buffer(32768)
        length = w.DWORD(len(path))
        image(process, 0, path, c.byref(length))
        if not Path(path.value).samefile(executable):
            raise RuntimeError("Unexpected trial host")
        query(process, 16, c.byref(flags), c.sizeof(flags))  # ProcessRedirectionTrustPolicy
    finally:
        close(process)
if flags.value:
    raise RuntimeError(f"Trial host inherited RedirectionGuard flags {flags.value}")
print(f"Trial host PID {pid.value}, RedirectionGuard flags 0, limited query")
