// Avis de droits des bibliothèques liées dans ffmpeg.exe et ffprobe.exe. Jellyfin livre les deux programmes sans eux.
//   node ffmpeg-notices.mjs   relit chaque licence à la version liée et écrit licences/ffmpeg-tiers.txt
// Les versions sont celles des recettes du dossier msys2 de jellyfin-ffmpeg. À revoir quand il change.
// Les bibliothèques GPL et LGPL sont dans SOURCES.md, avec leurs sources.
import { writeFileSync } from 'node:fs';

const github = (repository, tag, ...files) => files.map((file) => `https://raw.githubusercontent.com/${repository}/${tag}/${file}`);
const gitlab = (host, repository, tag, ...files) => files.map((file) => `https://${host}/${repository}/-/raw/${tag}/${file}`);
const vulkan = 'vulkan-sdk-1.4.350.1';
const list = [
  ['AMF 1.5.2', github('GPUOpen-LibrariesAndSDKs/AMF', 'v1.5.2', 'LICENSE.txt')],
  ['Brotli 1.2.0', github('google/brotli', 'v1.2.0', 'LICENSE')],
  ['bzip2 1.0.8', github('libarchive/bzip2', 'bzip2-1.0.8', 'LICENSE')],
  ['dav1d 1.5.4', github('videolan/dav1d', '1.5.4', 'COPYING')],
  ['FDK AAC, variante Fedora, sans HE-AAC ni HE-AAC v2, 9896ddc', gitlab('gitlab.freedesktop.org', 'wtaymans/fdk-aac-stripped', '9896ddc0d08bb3f764f01d5e372bec1c068ad8f5', 'NOTICE')],
  ['Fontconfig 2.17.1', gitlab('gitlab.freedesktop.org', 'fontconfig/fontconfig', '2.17.1', 'COPYING')],
  ['FreeType 2.14.3', github('freetype/freetype', 'VER-2-14-3', 'docs/FTL.TXT')],
  ['glslang', github('KhronosGroup/glslang', vulkan, 'LICENSE.txt')],
  ['HarfBuzz 14.2.1', github('harfbuzz/harfbuzz', '14.2.1', 'COPYING')],
  ['libass 0.17.5', github('libass/libass', '0.17.5', 'COPYING')],
  ['libogg 1.3.6', github('xiph/ogg', 'v1.3.6', 'COPYING')],
  ['libopenmpt 0.8.7', github('OpenMPT/openmpt', 'libopenmpt-0.8.7', 'LICENSE')],
  ['libpng 1.6.58', github('pnggroup/libpng', 'v1.6.58', 'LICENSE')],
  ['libtheora 1.2.0', github('xiph/theora', 'v1.2.0', 'COPYING', 'LICENSE')],
  ['libunibreak 7.0', github('adah1972/libunibreak', 'libunibreak_7_0', 'LICENCE')],
  ['libvorbis 1.3.7', github('xiph/vorbis', 'v1.3.7', 'COPYING')],
  ['libvpl 2.17.0', github('intel/libvpl', 'v2.17.0', 'LICENSE')],
  ['libvpx 1.16.0', github('webmproject/libvpx', 'v1.16.0', 'LICENSE', 'PATENTS')],
  ['libwebp 1.6.0', github('webmproject/libwebp', 'v1.6.0', 'COPYING', 'PATENTS')],
  ['libxml2 2.15.3', github('GNOME/libxml2', 'v2.15.3', 'Copyright')],
  ['nv-codec-headers 12.0.16.1', github('FFmpeg/nv-codec-headers', '451da99614412a7f9526ef301a5ee0c7a6f9ad76', 'include/ffnvcodec/nvEncodeAPI.h')],
  ['OpenCL ICD Loader 2023.04.17', github('KhronosGroup/OpenCL-ICD-Loader', 'v2023.04.17', 'LICENSE')],
  ['Opus 1.6.1', github('xiph/opus', 'v1.6.1', 'COPYING')],
  ['Shaderc 2026.2', github('google/shaderc', 'v2026.2', 'LICENSE')],
  ['SPIRV-Cross', github('KhronosGroup/SPIRV-Cross', vulkan, 'LICENSE')],
  ['SPIRV-Headers', github('KhronosGroup/SPIRV-Headers', vulkan, 'LICENSE')],
  ['SPIRV-Tools', github('KhronosGroup/SPIRV-Tools', vulkan, 'LICENSE')],
  ['SVT-AV1 4.3.0', gitlab('gitlab.com', 'AOMediaCodec/SVT-AV1', 'v4.3.0', 'LICENSE.md', 'PATENTS.md')],
  ['Vulkan-Headers 1.4.355', github('KhronosGroup/Vulkan-Headers', 'v1.4.355', 'LICENSE.md')],
  ['Vulkan Shim Loader 65b3936', github('BtbN/Vulkan-Shim-Loader', '65b3936528cd92eb4ea3de485d03f858a3850484', 'LICENSE')],
  ['zimg 3.0.6', github('sekrit-twc/zimg', 'release-3.0.6', 'COPYING')],
  ['zlib 1.3.2', github('madler/zlib', 'v1.3.2', 'LICENSE')],
];

async function read(url) {
  const answer = await fetch(url);
  if (!answer.ok || /text\/html/.test(answer.headers.get('content-type'))) throw Error(`${url} : ${answer.status}`);
  const text = (await answer.text()).replaceAll('\r\n', '\n');
  // Un en-tête de code ne porte ses droits que dans son premier commentaire.
  return (url.endsWith('.h') ? /\/\*[^]*?\*\//.exec(text)[0] : text).trim();
}

const missing = [];
const parts = await Promise.all(list.map(async ([name, urls]) => {
  const texts = await Promise.all(urls.map((url) => read(url).catch((error) => void missing.push(error.message))));
  return `=== ${name} ===\n${urls.join('\n')}\n\n${texts.join('\n\n')}\n`;
}));
if (missing.length) throw Error(`Licences introuvables :\n${missing.join('\n')}`);
writeFileSync(new URL('licences/ffmpeg-tiers.txt', import.meta.url), `Bibliothèques liées dans ffmpeg.exe et ffprobe.exe

Ces programmes sont ceux que publie Jellyfin, sans changement. Les bibliothèques GPL et LGPL qu'ils contiennent
sont dans SOURCES.md, avec l'adresse de leurs sources.

This software is based in part on the work of the FreeType Project.

${parts.join('\n\n')}`);
console.log(list.length, 'bibliothèques');
