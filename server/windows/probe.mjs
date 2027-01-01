// A restoration is healthy only if an actual API boot and an HTTP ping both succeed.
import { bootstrap } from '../app/dist/workers/api.js';
import { closePools } from '../app/dist/utils/database.js';
const app = await bootstrap();
let code = 1;
try {
  const address = app.getHttpServer().address();
  if (address.address !== '127.0.0.1') throw new Error('Unexpected probe listener');
  const response = await fetch('http://127.0.0.1:' + address.port + '/api/server/ping', {
    signal: AbortSignal.timeout(5000),
  });
  if (response.ok && (await response.json()).res === 'pong') code = 0;
} finally {
  await app.close();
  await (await import('./images.mjs')).exiftool.end();
  await closePools();
}
process.exit(code);
