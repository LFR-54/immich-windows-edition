"""The Vitrine Windows host owns the port, process lifetime and CPU budget."""
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True
if os.environ["IMMICH_HOST"] != "127.0.0.1" or os.environ["MACHINE_LEARNING_WORKERS"] != "1":
    raise ValueError("Expected one worker on loopback")
port = int(os.environ["IMMICH_PORT"])
if not 0 < port < 65536 or not Path(os.environ["MACHINE_LEARNING_CACHE_FOLDER"]).is_absolute():
    raise ValueError("Invalid host settings")

os.environ.update(
    OPENBLAS_NUM_THREADS="1", OMP_NUM_THREADS="1", RAYON_NUM_THREADS="1",
    TOKENIZERS_PARALLELISM="false", MACHINE_LEARNING_REQUEST_THREADS="1",
    MACHINE_LEARNING_MODEL_INTER_OP_THREADS="1", MACHINE_LEARNING_MODEL_INTRA_OP_THREADS="2",
    MACHINE_LEARNING_MODEL_ARENA="false", MACHINE_LEARNING_MODEL_TTL_POLL_S="0",
    MACHINE_LEARNING_ANN="false", MACHINE_LEARNING_RKNN="false",
    MACHINE_LEARNING_MODEL_REVISION="v2",
)
import ctypes
for component in ("msvcp140.dll", "msvcp140_1.dll"):
    try:
        # Application directory and System32. Never look in the working directory or PATH.
        ctypes.WinDLL(component, winmode=0x200 | 0x800)
    except OSError as error:
        raise RuntimeError(f"Microsoft Visual C++ x64 runtime required: {component}") from error

import cv2
import uvicorn
from immich_ml.main import app

import onnxruntime

onnxruntime.disable_telemetry_events()
cv2.setNumThreads(1)
uvicorn.run(app, host="127.0.0.1", port=port, loop="asyncio", http="h11", ws="none",
            workers=1, timeout_keep_alive=2, access_log=False, proxy_headers=False, log_level="warning")

