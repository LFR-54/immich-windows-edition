"""Un processus et toute sa descendance, vus par Windows, en JSON.

Usage : python -I -S -B processus.py <identifiant>
Bien plus rapide que PowerShell, et ne lit la ligne de commande que des processus de l'essai.
"""

import ctypes
import json
import struct
import sys

ntdll, kernel32 = ctypes.WinDLL("ntdll"), ctypes.WinDLL("kernel32")
kernel32.OpenProcess.restype = ctypes.c_void_p
kernel32.CloseHandle.argtypes = [ctypes.c_void_p]
ntdll.NtQueryInformationProcess.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p]

SYSTEM_PROCESSES, COMMAND_LINE = 5, 60
QUERY_LIMITED_INFORMATION = 0x1000
TOO_SMALL = 0xC0000004


def text(buffer, at):
    """Texte d'une UNICODE_STRING placée à `at`, dont les caractères sont dans le même tampon."""
    length, address = struct.unpack_from("H6xQ", buffer, at)
    start = address - ctypes.addressof(buffer)
    return buffer[start : start + length].decode("utf-16-le", "replace") if address else ""


def everything():
    size, status = 1 << 20, TOO_SMALL
    while status == TOO_SMALL:
        size *= 2
        buffer = ctypes.create_string_buffer(size)
        status = ntdll.NtQuerySystemInformation(SYSTEM_PROCESSES, buffer, size, None) & 0xFFFFFFFF
    if status:
        raise OSError(f"NtQuerySystemInformation : {status:#x}")
    at, following = 0, 1
    while following:
        (following,) = struct.unpack_from("I", buffer, at)
        born, user, kernel = struct.unpack_from("3q", buffer, at + 32)
        identifier, parent = struct.unpack_from("2Q", buffer, at + 80)
        committed, peak = struct.unpack_from("2Q", buffer, at + 184)
        yield {
            "id": identifier,
            "parent": parent,
            "born": born,
            "name": text(buffer, at + 56),
            "cpu": (user + kernel) / 1e7,
            "memory": committed / (1 << 20),
            "peak": peak / (1 << 20),
        }
        at += following


def command(identifier):
    process = kernel32.OpenProcess(QUERY_LIMITED_INFORMATION, False, identifier)
    if not process:
        return ""
    try:
        buffer = ctypes.create_string_buffer(1 << 17)
        status = ntdll.NtQueryInformationProcess(process, COMMAND_LINE, buffer, len(buffer), None)
        return "" if status else text(buffer, 0)
    finally:
        kernel32.CloseHandle(process)


def family(identifier):
    everyone = list(everything())
    found = [item for item in everyone if item["id"] == identifier]
    # Un identifiant resservi à un autre processus ne fait pas de lui un parent : un enfant naît après.
    for elder in found:
        found += [item for item in everyone if item["parent"] == elder["id"] and item["born"] >= elder["born"] and item["id"]]
    return [item | {"command": command(item["id"])} for item in found]


print(json.dumps(family(int(sys.argv[1]))))
