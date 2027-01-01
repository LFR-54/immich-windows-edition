"""Assemble the Windows CPU runtime from the local, pinned input cache."""
import hashlib
import json
import shutil
import subprocess
import sys
import zipfile
from pathlib import Path, PurePosixPath

HERE = Path(__file__).resolve().parent
SOURCE_DIGEST = "937860dd66ddfdf84d3c03e488bed9f94bbfde33440085aa86934646f6b07317"


def unpack(archive: Path, target: Path) -> None:
    with zipfile.ZipFile(archive) as wheel:
        for record in wheel.infolist():
            name = record.filename
            parts = PurePosixPath(name).parts
            if name.startswith("/") or "\\" in name or ":" in name or ".." in parts:
                raise ValueError(f"Unexpected archive path {name}")
            if record.is_dir() or any(p in {"tests", "__pycache__", "test", "f2py", "distutils"} for p in parts):
                continue
            if name.startswith(("onnxruntime/transformers/", "onnxruntime/quantization/", "onnxruntime/datasets/")):
                continue
            if name.endswith((".pyi", ".pdb", ".lib", ".h", ".hpp", ".exe.manifest", ".a")):
                continue
            if name.startswith(("cv2/opencv_videoio_ffmpeg", "cv2/data/")) or name in {
                "onnxruntime/capi/onnxruntime.dll", "pythonw.exe", "pythonw.exe.manifest",
            }:
                continue
            if parts[0].endswith(".data"):
                if parts[1] not in {"purelib", "platlib"}:
                    raise ValueError(name)
                parts = parts[2:]
            dest = target.joinpath(*parts)
            dest.parent.mkdir(parents=True, exist_ok=True)
            with wheel.open(record) as source, dest.open("xb") as out:
                shutil.copyfileobj(source, out)


def assemble(source: Path, cache: Path, dest: Path, git: Path) -> None:
    lock = json.loads((HERE / "wheels.json").read_text(encoding="utf-8"))
    digest = hashlib.sha256()
    for path in sorted((source / "immich_ml").rglob("*.py")):
        digest.update(path.relative_to(source).as_posix().encode() + b"\0" + path.read_bytes())
    if digest.hexdigest() != SOURCE_DIGEST:
        raise ValueError("Unexpected Immich ML source")
    for filename, (_, expected) in lock.items():
        with (cache / filename).open("rb") as file:
            if hashlib.file_digest(file, "sha256").hexdigest() != expected:
                raise ValueError(f"Unexpected hash for {filename}")
    dest.mkdir(parents=True, exist_ok=False)
    python = dest / "python"
    libs = python / "Lib"
    for filename in lock:
        if filename.endswith(".whl"):
            unpack(cache / filename, libs)
        elif filename.endswith(".zip"):
            unpack(cache / filename, python)
    (python / "python314._pth").write_text("python314.zip\n.\nLib\n..\n", encoding="ascii")
    model = libs / "immich_model"
    model.mkdir()
    for item in ("constants.py", "constants.LICENSE"):
        shutil.copyfile(cache / item, model / item)
    for path in (source / "immich_ml").rglob("*.py"):
        if path.name in {"__main__.py", "gunicorn_conf.py", "prepare.py"}:
            continue
        target = dest / path.relative_to(source)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(path, target)
    shutil.copyfile(source.parent / "LICENSE", dest / "LICENSE")
    for args in (["--check"], []):
        subprocess.run([git, "apply", *args, HERE / "windows.patch"], cwd=dest, check=True)
    for item in ("start.py", "vitrine_models.py", "models.json"):
        shutil.copyfile(HERE / item, dest / item)
    files = [p for p in dest.rglob("*") if p.is_file()]
    print(f"ML files {len(files)} bytes {sum(p.stat().st_size for p in files)}")


if __name__ == "__main__":
    assemble(*(Path(arg).resolve() for arg in sys.argv[1:]))

