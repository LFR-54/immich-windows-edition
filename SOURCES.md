# Sources

Immich Windows Edition est distribué sous [AGPL-3.0](LICENSE). Chaque version publiée donne toutes ses sources, au même endroit que l'installateur.

| Quoi | Où |
|---|---|
| Notre code et nos correctifs | Ce dépôt. Le programme en livre aussi une copie, `licences\immich-windows-edition-sources.zip`, que le site propose en bas de page |
| Immich 4.0.1, avant nos correctifs | [immich-app/immich, v4.0.1](https://github.com/immich-app/immich/tree/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a), et dans l'archive ci-dessous |
| Composants GPL, LGPL, MPL et AGPL | `sources-tierces.tar`, joint à la version, ou les adresses ci-dessous |
| Les autres composants | `licences\inventaire.json`, à côté du programme, donne leur version, leur licence et leur adresse |

Les archives `.src.tar.zst` contiennent aussi la recette de construction et les correctifs de MSYS2. Celles de jellyfin-ffmpeg sont dans son dossier `msys2`. Le correctif et la recette de walkrs sont dans [server/walkrs](server/walkrs).

ffmpeg.exe et ffprobe.exe sont ceux que publie Jellyfin, sans changement. Ils contiennent FDK AAC dans la variante approuvée par Fedora, sans les profils HE-AAC et HE-AAC v2. Sa compatibilité avec la GPL est admise par [le service juridique de Red Hat](https://bugzilla.redhat.com/show_bug.cgi?id=1501522) et discutée par d'autres.

| Composant | Licence | Sert à |
|---|---|---|
| [Immich 4.0.1](https://github.com/immich-app/immich/archive/276e3c4d6ad2090ae82fbd530a3cef6912ecae1a.tar.gz) | AGPL-3.0 | Le serveur et son site |
| [walkrs 0.0.17](https://github.com/immich-app/walkrs/archive/92a1516cc347726670848f26bcfcbe5dc343a5b8.tar.gz) | AGPL-3.0 selon package.json, MIT selon LICENSE | Le serveur |
| [jellyfin-ffmpeg 8.1.3-2](https://github.com/jellyfin/jellyfin-ffmpeg/archive/refs/tags/v8.1.3-2.tar.gz) | GPL-3.0-or-later | Vidéos |
| [x264 0480cb0](https://github.com/mirror/x264/archive/0480cb05fa188d37ae87e8f4fd8f1aea3711f7ee.tar.gz) | GPL-2.0-or-later | jellyfin-ffmpeg |
| [x265 e9b8812](https://github.com/Multicorewareinc/x265/archive/e9b88125dc21393b3fd8d68e98083bdfb89778a8.tar.gz) | GPL-2.0-or-later | jellyfin-ffmpeg |
| [libplacebo 7.360.1](https://github.com/haasn/libplacebo/archive/refs/tags/v7.360.1.tar.gz) | LGPL-2.1-or-later | jellyfin-ffmpeg |
| [libbluray 1.4.1](https://download.videolan.org/pub/videolan/libbluray/1.4.1/libbluray-1.4.1.tar.xz) | LGPL-2.1-or-later | jellyfin-ffmpeg |
| [LAME 3.100](https://downloads.sourceforge.net/lame/lame-3.100.tar.gz) | LGPL-2.0-or-later | jellyfin-ffmpeg |
| [FDK AAC 9896ddc](https://gitlab.freedesktop.org/wtaymans/fdk-aac-stripped/-/tree/9896ddc0d08bb3f764f01d5e372bec1c068ad8f5) | FDK-AAC | jellyfin-ffmpeg |
| [chromaprint 1.6.0](https://github.com/acoustid/chromaprint/releases/download/v1.6.0/chromaprint-1.6.0.tar.gz) | LGPL-2.1-or-later | jellyfin-ffmpeg |
| [FFTW 3.3.11](https://www.fftw.org/fftw-3.3.11.tar.gz) | GPL-2.0-or-later | jellyfin-ffmpeg |
| [GMP 6.3.0](https://ftp.gnu.org/gnu/gmp/gmp-6.3.0.tar.xz) | LGPL-3.0-or-later OR GPL-2.0-or-later | jellyfin-ffmpeg |
| [FriBidi 1.0.16](https://github.com/fribidi/fribidi/releases/download/v1.0.16/fribidi-1.0.16.tar.xz) | LGPL-2.1-or-later | jellyfin-ffmpeg |
| [XZ Utils 5.8.3](https://github.com/tukaani-project/xz/releases/download/v5.8.3/xz-5.8.3.tar.xz) | 0BSD AND LGPL-2.1-or-later AND GPL-2.0-or-later | jellyfin-ffmpeg |
| [FreeType 2.14.3](https://sourceforge.net/projects/freetype/files/freetype2/2.14.3/freetype-2.14.3.tar.xz) | GPL-2.0-or-later OR FTL | jellyfin-ffmpeg |
| [libiconv 1.19](https://ftpmirror.gnu.org/gnu/libiconv/libiconv-1.19.tar.gz) | LGPL-2.1-or-later | jellyfin-ffmpeg, PostgreSQL |
| [gettext 1.0](https://ftpmirror.gnu.org/gnu/gettext/gettext-1.0.tar.xz) | LGPL-2.1-or-later | PostgreSQL |
| [pillow-jxl-plugin 1.3.8](https://files.pythonhosted.org/packages/source/p/pillow_jxl_plugin/pillow_jxl_plugin-1.3.8.tar.gz) | GPL-3.0-or-later | Reconnaissance d'images |
| [orjson 3.13.0](https://files.pythonhosted.org/packages/source/o/orjson/orjson-3.13.0.tar.gz) | MPL-2.0 AND (Apache-2.0 OR MIT) | Reconnaissance d'images |
| [ua-parser-js 2.0.10](https://registry.npmjs.org/ua-parser-js/-/ua-parser-js-2.0.10.tgz) | AGPL-3.0-or-later | Serveur |
| [cairo 1.18.6-2](https://repo.msys2.org/mingw/sources/mingw-w64-cairo-1.18.6-2.src.tar.zst) | LGPL-2.1-or-later OR MPL-1.1 | Images |
| [fftw 3.3.11-2](https://repo.msys2.org/mingw/sources/mingw-w64-fftw-3.3.11-2.src.tar.zst) | GPL-2.0-or-later | Images |
| [freetype 2.15.0-1](https://repo.msys2.org/mingw/sources/mingw-w64-freetype-2.15.0-1.src.tar.zst) | GPL-2.0-or-later OR FTL | Images |
| [fribidi 1.0.18-1](https://repo.msys2.org/mingw/sources/mingw-w64-fribidi-1.0.18-1.src.tar.zst) | LGPL-2.1-or-later | Images |
| [gcc-libs 16.2.0-1](https://repo.msys2.org/msys/sources/gcc-16.2.0-1.src.tar.zst) | LGPL-2.1-or-later AND GPL-3.0-or-later WITH GCC-exception-3.1 AND GFDL-1.3-or-later | Valkey |
| [gdk-pixbuf2 2.44.8-2](https://repo.msys2.org/mingw/sources/mingw-w64-gdk-pixbuf2-2.44.8-2.src.tar.zst) | LGPL-2.1-or-later | Images |
| [gettext-runtime 1.0-2](https://repo.msys2.org/mingw/sources/mingw-w64-gettext-1.0-2.src.tar.zst) | GPL-3.0-or-later AND LGPL-2.1-or-later | Images |
| [glib2 2.90.3-2](https://repo.msys2.org/mingw/sources/mingw-w64-glib2-2.90.3-2.src.tar.zst) | LGPL-2.1-or-later | Images |
| [graphite2 1.3.15-1](https://repo.msys2.org/mingw/sources/mingw-w64-graphite2-1.3.15-1.src.tar.zst) | LGPL-2.1-or-later | Images |
| [jbigkit 2.2-1](https://repo.msys2.org/mingw/sources/mingw-w64-jbigkit-2.2-1.src.tar.zst) | GPL-2.0-or-later | Images |
| [lcms2 2.20-1](https://repo.msys2.org/mingw/sources/mingw-w64-lcms2-2.20-1.src.tar.zst) | MIT AND GPL-3.0-or-later | Images |
| [libdatrie 0.2.14-1](https://repo.msys2.org/mingw/sources/mingw-w64-libdatrie-0.2.14-1.src.tar.zst) | LGPL | Images |
| [libde265 1.1.3-2](https://repo.msys2.org/mingw/sources/mingw-w64-libde265-1.1.3-2.src.tar.zst) | LGPL-3.0-or-later, MIT | Images |
| [libexif 0.6.26-1](https://repo.msys2.org/mingw/sources/mingw-w64-libexif-0.6.26-1.src.tar.zst) | LGPL-2.1 | Images |
| [libheif 1.23.7-3](https://repo.msys2.org/mingw/sources/mingw-w64-libheif-1.23.7-3.src.tar.zst) | LGPL-3.0 AND MIT | Images |
| [libiconv 1.19.1-1](https://repo.msys2.org/mingw/sources/mingw-w64-libiconv-1.19.1-1.src.tar.zst) | LGPL-2.1-or-later, documentation:GPL-3.0-or-later | Images |
| [libidn2 2.3.8-5](https://repo.msys2.org/mingw/sources/mingw-w64-libidn2-2.3.8-5.src.tar.zst) | GPL-2.0-or-later, LGPL-3.0-or-later | Images |
| [libimagequant 4.4.1-1](https://repo.msys2.org/mingw/sources/mingw-w64-libimagequant-4.4.1-1.src.tar.zst) | GPL-3.0-or-later, OR, custom | Images |
| [libraw 0.22.3-1](https://repo.msys2.org/mingw/sources/mingw-w64-libraw-0.22.3-1.src.tar.zst) | LGPL-2.1 OR CDDL-1.0 | Images |
| [librsvg 2.63.5-1](https://repo.msys2.org/mingw/sources/mingw-w64-librsvg-2.63.5-1.src.tar.zst) | LGPL-2.1-or-later | Images |
| [libthai 0.1.30-1](https://repo.msys2.org/mingw/sources/mingw-w64-libthai-0.1.30-1.src.tar.zst) | LGPL-2.1-or-later | Images |
| [libunistring 1.5-1](https://repo.msys2.org/mingw/sources/mingw-w64-libunistring-1.5-1.src.tar.zst) | LGPL-3.0-or-later OR GPL-3.0-or-later | Images |
| [libvips 8.19.0-1](https://repo.msys2.org/mingw/sources/mingw-w64-libvips-8.19.0-1.src.tar.zst) | LGPL-2.1-or-later | Images |
| [libx264 0.165.r3222.b35605a-3](https://repo.msys2.org/mingw/sources/mingw-w64-x264-0.165.r3222.b35605a-3.src.tar.zst) | GPL-2.0-or-later | Images |
| [lz4 1.12.0-1](https://repo.msys2.org/mingw/sources/mingw-w64-lz4-1.12.0-1.src.tar.zst) | BSD-2-Clause AND GPL-2.0-or-later | Images |
| [msys2-runtime 3.6.12-1](https://repo.msys2.org/msys/sources/msys2-runtime-3.6.12-1.src.tar.zst) | LGPL-3.0-or-later avec exception de liaison, outils GPL-3.0-or-later | Valkey |
| [pango 1.59.0-1](https://repo.msys2.org/mingw/sources/mingw-w64-pango-1.59.0-1.src.tar.zst) | LGPL-2.1 | Images |
| [x265 4.4-1](https://repo.msys2.org/mingw/sources/mingw-w64-x265-4.4-1.src.tar.zst) | GPL | Images |
| [xz 5.8.5-1](https://repo.msys2.org/mingw/sources/mingw-w64-xz-5.8.5-1.src.tar.zst) | 0BSD AND LGPL-2.1-or-later AND GPL-2.0-or-later | Images |
| [zstd 1.6.0-1](https://repo.msys2.org/mingw/sources/mingw-w64-zstd-1.6.0-1.src.tar.zst) | BSD-3-Clause OR GPL-2.0-or-later | Images |
| [Perl 5.32.1](https://www.cpan.org/src/5.0/perl-5.32.1.tar.xz) | Artistic-1.0-Perl OR GPL-1.0-or-later | ExifTool |
| [GMP 6.1.2](https://ftp.gnu.org/gnu/gmp/gmp-6.1.2.tar.xz) | LGPL-3.0-or-later OR GPL-2.0-or-later | ExifTool |
| [Eigen 1d8b82b](https://github.com/eigen-mirror/eigen/archive/1d8b82b0740839c0de7f1242a3585e3390ff5f33.tar.gz) | MPL-2.0 | Reconnaissance d'images |

Ce tableau est écrit par `installer/third-party.mjs`.
