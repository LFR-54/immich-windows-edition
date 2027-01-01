// Compare image loading by the real Node addon, or probe a supplied MP4 with all three external tools.
import { createRequire } from 'node:module';
import { copyFile, mkdir, readdir, unlink, rmdir } from 'node:fs/promises';
import { basename, extname, join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { execFileSync } from 'node:child_process';
import assert from 'node:assert/strict';

const [bundle, samples, destination, slice = '0', total = '1', ffmpeg] = process.argv.slice(2);
const folder = join(resolve(destination), `é 写真 ` + slice);
await mkdir(folder, { recursive: false });
try {
  if (slice === 'video') {
    const { ExifTool } = createRequire(resolve(bundle, 'app/package.json'))('exiftool-vendored');
    const tool = new ExifTool({ maxProcs: 1 });
    try {
      for (const name of ['-é写.mp4', 'é%03d写真.mp4', '-%é写真.mp4']) {
        const path = join(folder, name);
        await copyFile(samples, path);
        try {
          const options = { windowsHide: true, encoding: 'utf8' };
          const size = execFileSync(join(ffmpeg, 'ffprobe.exe'), ['-v', 'error', '-select_streams', 'v:0',
            '-show_entries', 'stream=width,height', '-of', 'csv=p=0', path], options).trim();
          const pixels = execFileSync(join(ffmpeg, 'ffmpeg.exe'), ['-nostdin', '-v', 'error', '-threads', '1',
            '-i', path, '-frames:v', '1', '-vf', 'scale=64:64', '-threads', '1', '-pix_fmt', 'rgb24',
            '-f', 'rawvideo', '-'], { windowsHide: true });
          const tags = await tool.read(path);
          assert.equal(pixels.length, 64 * 64 * 3);
          assert.equal(size, tags.ImageWidth + ',' + tags.ImageHeight);
          console.log(name, 'ffprobe', size, 'ffmpeg', pixels.length, 'ExifTool', tags.FileType, tags.FileName);
        } finally { await unlink(path); }
      }
    } finally { await tool.end(); }
  } else {
    const { decodeImage, imageDimensions } = await import(pathToFileURL(resolve(bundle, 'index.js')).href);
    const known = /\.(3fr|arw|cr2|cr3|dng|erf|fff|iiq|kdc|mrw|nef|nrw|orf|ori|pef|psd|raf|raw|rw2|rwl|sr2|srf|srw|x3f|avif|bmp|gif|jpeg|jpg|png|webp|heic|heif|jp2|jpe|jxl|svg|tif|tiff)$/i;
    const files = (await readdir(samples, { recursive: true })).filter(f => known.test(f)).sort()
      .filter((_, i) => i % Number(total) === Number(slice));
    const attempt = async input => {
      try {
        const image = await decodeImage(input, { profile: 'p3', strict: true, size: 1440 });
        const size = [image.width, image.height];
        image.close();
        return size.join('x');
      } catch (error) {
        return 'FAILED ' + String(error.message).split('\n')[0].slice(0, 110);
      }
    };
    for (const [i, name] of files.entries()) {
      const source = join(samples, name);
      const copy = join(folder, '-é%写真' + i + extname(name));
      await copyFile(source, copy);
      try {
        const plain = await attempt(source);
        const accent = await attempt(copy);
        console.log(plain === accent ? 'same' : 'DIFFERENT', name, plain, accent === plain ? '' : accent);
        if (plain !== accent) process.exitCode = 1;
        if (/\.(rw2|cr2|arw|raf|nef)$/i.test(name) && !plain.startsWith('FAILED')) {
          assert.deepEqual(await imageDimensions(copy), await imageDimensions(source), basename(name));
        }
      } finally { await unlink(copy); }
    }
  }
} finally { await rmdir(folder); }
