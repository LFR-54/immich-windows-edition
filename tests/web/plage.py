"""Lecture authentifiée locale suspendue pendant le remplacement d'une vidéo d'essai."""
import ctypes as c
import hashlib
import http.client
import json
from pathlib import Path
import socket
import sys
import time
import uuid

kernel = c.WinDLL("kernel32", use_last_error=True)
open_file = kernel.CreateFileW
open_file.argtypes = [c.c_wchar_p, c.c_uint32, c.c_uint32, c.c_void_p, c.c_uint32, c.c_uint32, c.c_void_p]
open_file.restype = c.c_void_p
failed = c.c_void_p(-1).value
request = json.loads(sys.stdin.readline())
path = Path(request["file"])
asset = str(uuid.UUID(request["id"]))
assert path.is_absolute() and path.name == asset + ".mp4"
assert path.drive.upper() in ("A:", "C:") and path.resolve() == path
with socket.socket() as sock:
    sock.settimeout(45)
    sock.setsockopt(socket.SOL_SOCKET, socket.SO_RCVBUF, 8192)
    sock.connect(("127.0.0.1", int(request["port"])))
    token = request["token"]
    sock.sendall((f"GET /api/assets/{asset}/video/playback HTTP/1.1\r\nHost: 127.0.0.1\r\n"
                  f"Authorization: Bearer {token}\r\nRange: bytes=0-\r\nConnection: close\r\n\r\n").encode("ascii"))
    response = http.client.HTTPResponse(sock)
    response.begin()
    assert response.status == 206 and int(response.getheader("Content-Length")) == path.stat().st_size
    sha = hashlib.sha256(response.read(4096))
    # Vérifier que la lecture HTTP maintient effectivement le fichier ouvert.
    def shared():
        handle = open_file(str(path), 0x80000000, 0, None, 3, 0, None)
        if handle != failed:
            kernel.CloseHandle(c.c_void_p(handle))
            return False
        return c.get_last_error() == 32

    assert shared()
    print(json.dumps({"etag": response.getheader("ETag"), "size": path.stat().st_size}), flush=True)
    assert sys.stdin.readline().strip() == "bloquer"
    assert shared()
    # La seconde ouverture autorise la lecture et l'écriture, exclut FILE_SHARE_DELETE.
    handle = open_file(str(path), 0x80000000, 3, None, 3, 0, None)
    if handle == failed:
        raise c.WinError(c.get_last_error())
    try:
        print("held", flush=True)
        assert sys.stdin.readline().strip() == "attendre"
        time.sleep(3)
    finally:
        assert kernel.CloseHandle(c.c_void_p(handle))
    print("free", flush=True)
    assert sys.stdin.readline().strip() == "lire"
    while data := response.read(65536):
        sha.update(data)
    print(sha.hexdigest(), flush=True)
