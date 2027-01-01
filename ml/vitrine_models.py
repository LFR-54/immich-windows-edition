"""Only fetch locked ONNX v2 components. No Hub login, model code or user inputs leave the process."""
import hashlib
import json
import os
import ssl
import tempfile
import threading
import urllib.request
from pathlib import Path

MODELS = json.loads(Path(__file__).with_name("models.json").read_text(encoding="utf-8"))
_lock = threading.Lock()


class SecureRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        if not newurl.startswith("https://"):
            raise RuntimeError("Model redirect must use HTTPS")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def valid(file: Path, expected: str, length: int) -> bool:
    if not file.is_file() or file.stat().st_size != length:
        return False
    with file.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest() == expected


def fetch(url: str, target: Path, expected: str, length: int) -> None:
    if valid(target, expected, length):
        return
    if os.environ.get("VITRINE_ML_OFFLINE") == "1":
        raise RuntimeError("Missing or invalid model in offline cache")
    target.parent.mkdir(parents=True, exist_ok=True)
    # Exclusive random name prevents following a pre-existing partial-file link.
    with tempfile.NamedTemporaryFile(dir=target.parent, prefix="vitrine-", suffix=".partial", delete=False) as file:
        tmp = Path(file.name)
    request = urllib.request.Request(url, headers={"User-Agent": "Vitrine-models/1"})
    try:
        opener = urllib.request.build_opener(
            SecureRedirect(), urllib.request.HTTPSHandler(context=ssl.create_default_context())
        )
        with opener.open(request, timeout=60) as response:
            if not response.url.startswith("https://"):
                raise RuntimeError("Expected HTTPS")
            with tmp.open("wb") as file:
                while data := response.read(1024 * 1024):
                    if file.tell() + len(data) > length:
                        raise ValueError("Oversized model")
                    file.write(data)
        if not valid(tmp, expected, length):
            raise RuntimeError(f"Invalid model component: {target.name}")
        tmp.replace(target)
    finally:
        tmp.unlink(missing_ok=True)


def ensure_model(name: str, task: str, part: str, directory: Path) -> None:
    model = MODELS.get(name)
    if not model or model["task"] != task:
        raise ValueError("This model is not in the Windows CPU manifest")
    root = Path(os.environ["MACHINE_LEARNING_CACHE_FOLDER"]).resolve()
    if directory.resolve() != (root / task / name / "v2").resolve():
        raise ValueError("Unexpected model directory")
    if part not in {Path(key).parts[0] for key in model["files"] if "/" in key}:
        raise ValueError("Invalid model component")
    with _lock:
        for folder in (directory, directory / part):
            if not folder.resolve().is_relative_to(root):
                raise ValueError("Model path leaves the cache")
            for stale in folder.glob("vitrine-*.partial"):
                stale.unlink(missing_ok=True)
        for filename, (sha, size) in model["files"].items():
            if "/" in filename and not filename.startswith(part + "/"):
                continue
            target = directory / filename
            if not target.resolve().is_relative_to(root):
                raise ValueError("Model path leaves the cache")
            url = f"https://huggingface.co/immich-app/{name}/resolve/{model['revision']}/{filename}"
            fetch(url, target, sha, size)

