"""Assign an unused test letter to a new disposable folder. Never enumerate drives."""
import ctypes
import os
from pathlib import Path
import stat
import subprocess
import sys

DRIVE = 'R:'
kernel = ctypes.WinDLL('kernel32', use_last_error=True)


def mapping():
    names = ctypes.create_unicode_buffer(32768)
    if kernel.QueryDosDeviceW(DRIVE, names, len(names)):
        return names.value
    if ctypes.get_last_error() != 2:
        raise ctypes.WinError(ctypes.get_last_error())
    return None


def change(action, folder):
    if action not in ('attach', 'detach') or not folder.is_absolute() or folder.name != 'subst-vitrine':
        raise ValueError('Expected attach or detach with a disposable test folder')
    if folder.drive.upper() not in ('C:', 'A:') or '..' in folder.parts:
        raise ValueError('Use a local scratch folder on C: or A:')
    for part in [*reversed(folder.parents), folder]:
        if part.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError('Unexpected reparse point')
    if not (folder / 'Photos').is_dir():
        raise ValueError('Missing test photos directory')
    target = '\\??\\' + str(folder)
    current = mapping()
    if action == 'attach':
        if current is not None or kernel.GetLogicalDrives() & (1 << (ord(DRIVE[0]) - ord('A'))):
            raise RuntimeError('Test letter unavailable')
        args = [str(folder)]
        expected = target
    else:
        if current is None:
            return
        if current != target:
            raise RuntimeError('Refusing to remove an unrelated drive')
        args = ['/D']
        expected = None
    system = ctypes.create_unicode_buffer(32768)
    if not kernel.GetSystemDirectoryW(system, len(system)):
        raise ctypes.WinError(ctypes.get_last_error())
    subprocess.run([Path(system.value) / 'subst.exe', DRIVE, *args], check=True,
                   creationflags=subprocess.CREATE_NO_WINDOW | subprocess.BELOW_NORMAL_PRIORITY_CLASS)
    if mapping() != expected:
        raise RuntimeError('Unexpected test drive mapping after ' + action)
    print(DRIVE, action, 'verified')


if __name__ == '__main__':
    change(sys.argv[1], Path(sys.argv[2]))
