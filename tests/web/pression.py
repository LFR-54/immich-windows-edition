"""Réservation non touchée pour le banc de reconversion Windows x64, dans un Job de 1 930 Mio."""
import ctypes as c
import sys

kernel = c.WinDLL("kernel32", use_last_error=True)
info = c.create_string_buffer(144)  # JOBOBJECT_EXTENDED_LIMIT_INFORMATION, x64
if c.sizeof(c.c_void_p) != 8 or not kernel.QueryInformationJobObject(None, 9, info, len(info), None):
    sys.exit("Job Windows x64 requis")
if not c.c_uint32.from_buffer(info, 16).value & 0x200 or c.c_uint64.from_buffer(info, 120).value != 1930 << 20:
    sys.exit("Limite de 1 930 Mio requise")
requested = int(sys.argv[1])
if not 0 < requested <= 600:
    sys.exit("Réservation hors plage")
kernel.VirtualAlloc.restype = c.c_void_p
region = kernel.VirtualAlloc(None, requested << 20, 0x3000, 4)
if not region:
    raise c.WinError(c.get_last_error())
try:
    print("ready", flush=True)
    sys.stdin.buffer.read(1)
finally:
    if not kernel.VirtualFree(c.c_void_p(region), 0, 0x8000):
        raise c.WinError(c.get_last_error())
