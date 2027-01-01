# Local AI of Immich 4.0.1

The built folder moves with the version of the program. Copying the files requires no system Python, pip, build tool, service or network access. The models are loaded separately.

## Building

From PowerShell, with a destination that does not exist and short paths for the preparation.

```powershell
.\ml\build.ps1 -Source C:\iwe\src\immich\machine-learning -Cache C:\iwe\astra\ia\cache -Git C:\iwe\tools\git\cmd\git.exe -Destination C:\iwe\build\out\ml
```

- The default mode is offline. Add `-Online` only on the preparation computer, to complete the cache. [wheels.json](wheels.json) pins the HTTPS addresses and SHA-256 of embedded CPython 3.14.11 x64, of 32 Python wheels, and of the constants and license of [immich-app/ml-models](https://github.com/immich-app/ml-models/tree/0de5234e6cc35ebc24edf6251e151df784559cb9). The assembler also checks the digest of the [Immich 4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a/machine-learning) Python files. It applies [windows.patch](windows.patch) to a dedicated copy.
- ONNX Runtime needs the x64 DLLs `msvcp140.dll` and `msvcp140_1.dll`. If Windows does not have them, an authorized builder can pass `-Crt <x64 Microsoft.VC*.CRT folder>` to include them next to `python.exe`. Only use files of verified origin whose redistribution is allowed by the [Microsoft license](https://learn.microsoft.com/en-us/cpp/windows/redistributing-visual-cpp-files?view=msvc-170). The option accepts the builder's files as they are. The assembler keeps the two `vcruntime140*.dll` files of CPython.
- Keep the licenses, the matching source of the port and the pinned inputs, in order to reproduce a released version. The tests, headers and ONNX conversion tools are left out of the package.

## Running

[The relay of the host](../host/src/ml.rs) runs `python\python.exe -I start.py` from `ml` with `IMMICH_HOST=127.0.0.1`, an ephemeral `IMMICH_PORT`, `MACHINE_LEARNING_WORKERS=1` and an absolute, persistent `MACHINE_LEARNING_CACHE_FOLDER`. It keeps the service off the local network, controls its Windows job and closes it when idle. Only the Immich server should be published. `GET /ping` on the process returns `pong` after startup. `POST /predict` inference requests are handled one at a time. Text search and visual analysis take turns in memory. The multilingual vocabulary is loaded before the ONNX session of the text model, so that their allocation peaks do not overlap. The integrity of the vocabulary and the weights is checked before loading.

On first use, [vitrine_models.py](vitrine_models.py) downloads only the components needed, from the Immich repositories on Hugging Face. [models.json](models.json) pins the revision, path, length and SHA-256 of each file. Transfers go through a private temporary file, which replaces the old one once validated. Every cold load checks the digests. During a repair, leave room for the file under way on top of the existing cache.

| Function | Accepted model | Bytes of the complete cache |
| --- | --- | ---: |
| Search by image and text | [ViT-B-16-SigLIP2__webli](https://huggingface.co/immich-app/ViT-B-16-SigLIP2__webli) | 1,139,856,153 |
| Faces | [buffalo_l](https://huggingface.co/immich-app/buffalo_l) | 191,352,133 |
| Text in images | [PP-OCRv5_mobile](https://huggingface.co/immich-app/PP-OCRv5_mobile) | 20,917,471 |

The weights are not part of the installation. Check your rights before use. [InsightFace](https://github.com/deepinsight/insightface#license) reserves its pretrained models for non-commercial research, unless separately authorized. Leave face recognition off outside that scope. Custom models, GPUs and the older Immich weights are outside the CPU profile shipped here.

An installation without later access to the Internet can receive a prepared copy of the files under `<cache>\<task>\<name>\v2\<path in the manifest>`. The process accepts `VITRINE_ML_OFFLINE=1` to forbid downloads and reject any missing or wrong file. This variable applies to the Python process started by the bench. The current host filters its environment.

## Checking

With a copy of the public [immich-app/test-assets](https://github.com/immich-app/test-assets) set and the weights present, the following command runs the real service in a temporary job on the loopback interface, limited to 25% CPU and 1,500 MiB of committed memory. It checks that the job closes and the process is gone. The warm times per model are the medians of three runs. The measurements depend on the processor, the content of the images and the Windows disk cache.

```powershell
& C:\iwe\build\out\ml\python\python.exe -I -B .\ml\test.py C:\iwe\src\test-assets C:\iwe\astra\ia\models
```
