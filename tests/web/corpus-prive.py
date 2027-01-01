"""Copie ou vérifie les onze fichiers autorisés. Aucune suppression et aucun nom source dans le rapport."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import sys


def require(condition):
    if not condition:
        raise ValueError("Vérifier le corpus, le dossier de travail ou les empreintes")


def safe(path):
    require(path.is_absolute() and path.drive.upper() in ("A:", "C:") and ".." not in path.parts)
    for part in [*reversed(path.parents), path]:
        require(not part.lstat().st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT)


def digest(path):
    before = path.stat()
    with path.open("rb") as stream:
        value = hashlib.file_digest(stream, "sha256").hexdigest()
    after = path.stat()
    require((before.st_mtime_ns, before.st_size) == (after.st_mtime_ns, after.st_size))
    return [value, before.st_size, before.st_mtime_ns]


def main(action, source, work):
    require(action in ("copier", "verifier"))
    safe(source)
    safe(work.parent)
    require(source != work and source not in work.parents and work not in source.parents)
    files = sorted(source.iterdir())
    extensions = ".dng .jpg .mov .mov .jpg .rw2 .jpg .rw2 .jpg .rw2 .mov".split()
    require([p.suffix.lower() for p in files] == extensions)
    for p in files:
        safe(p)
        require(stat.S_ISREG(p.lstat().st_mode))
    if action == "copier":
        work.mkdir()
        (work / "Photos").mkdir()
    safe(work / "Photos")
    manifest = work / "initial.json"
    if action == "verifier":
        safe(manifest)
        proof = json.loads(manifest.read_text(encoding="utf-8"))
    else:
        proof = {}
    for i, p in enumerate(files):
        target = work / "Photos" / f"asset{i:02d}{extensions[i]}"
        expected = digest(p)
        if action == "copier":
            with p.open("rb") as src, target.open("xb") as dst:
                shutil.copyfileobj(src, dst, 1 << 20)
            os.utime(target, ns=(p.stat().st_atime_ns, expected[2]))
            proof[target.name] = expected
        safe(target)
        require(proof[target.name] == expected == digest(target))
        print(target.name, "SHA-256, taille et date concordants", flush=True)
    if action == "copier":
        with manifest.open("x", encoding="utf-8") as out:
            json.dump(proof, out)


if __name__ == "__main__":
    try:
        main(sys.argv[1], Path(sys.argv[2]), Path(sys.argv[3]))
    except Exception as error:
        sys.exit(f"Contrôle du corpus interrompu ({type(error).__name__})")
