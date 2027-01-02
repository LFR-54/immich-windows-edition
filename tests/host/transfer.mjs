// Change of computer: encrypted export, import, with then without the photos. Then database destroyed and rebuilt.
// Usage: node transfer.mjs <program> <new data folder> <test-assets corpus>
import { cpSync, existsSync, readFileSync, readdirSync, renameSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { Bench, check, finish, until } from './bench.mjs';

const [root, data, corpus] = process.argv.slice(2);
const bench = await Bench.create(root, data);
await bench.launch();
await bench.start();
await bench.admin();
await bench.album('Holidays');
const photo = `${corpus}/formats/jpg/el_torcal_rocks.jpg`;
const id = await bench.upload(photo);
await until(() => bench.thumbnail(id), 90, 300);
const backup = await bench.backUp();

const file = `${bench.data}/tmp/transport.iwe`;
const passphrase = "a long enough test passphrase";
await bench.ask({ cmd: 'export', name: backup.name, file, passphrase });
check('database not visible in the export', !readFileSync(file).includes('PGDMP'), `${(readFileSync(file).length / 1e6).toFixed(1)} MB`);
await bench.stop();

/** Restores the export in a new installation and returns its state. */
const moveTo = async (suffix, prepare) => {
  const other = await Bench.create(root, `${data} ${suffix}`);
  prepare(other);
  await other.launch();
  const refused = await other.ask({ cmd: 'import', file, passphrase: 'another long passphrase' }).catch((error) => error.message);
  check('wrong passphrase refused', typeof refused === 'string' && refused.includes('phrase secrète'), refused);
  const name = await other.ask({ cmd: 'import', file, passphrase });
  const result = await other.outcome({ cmd: 'restore', name });
  other.token = bench.token;
  check('same account, same albums', result.good && (await other.albums()) === 'Holidays', `${result.text} (${result.seconds})`);
  return other;
};
const whole = await moveTo('bis', (other) => cpSync(`${bench.data}/media`, `${other.data}/media`, { recursive: true }));
const response = await fetch(`http://127.0.0.1:${whole.port}/api/assets/${id}/original`, { headers: { authorization: `Bearer ${whole.token}` } });
const original = Buffer.from(await response.arrayBuffer());
check('photo and preview found, media folder copied back', original.equals(readFileSync(photo)) && (await whole.thumbnail(id))?.length > 1000, `${original.length} identical bytes`);
await whole.quit();
const bare = await moveTo('ter', () => {});
check('without the photos: the server opens all the same and says so', (await bare.status()).notice.text.includes('media'));
await bare.quit();

// Port of the database taken by another program: the healthy database must not move.
const { ports } = JSON.parse(readFileSync(`${data}/config/settings.json`, 'utf8'));
const asides = () => readdirSync(data).filter((name) => name.startsWith('db.'));
const refuse = async (settings = false) => {
  const before = (await bench.status()).notice?.text;
  await bench.ask({ cmd: 'restore', name: backup.name, settings });
  return until(async () => {
    const status = await bench.status();
    return status.notice?.text !== before && status.phase === 'failed' && status;
  }, 60, 100);
};
const blocker = createServer().listen(ports.postgres, '127.0.0.1');
let status = await refuse(true);
check('busy port: restore refused, nothing moved', status.blockedRestore === backup.name && status.blockedSettings && !status.notice.good && asides().length === 0, status.notice.text);
await new Promise((done) => blocker.close(done));
await bench.start();
check('the original database answers afterwards', (await bench.albums()) === 'Holidays');
await bench.stop();

renameSync(`${data}/db`, `${data}/ailleurs`);
await bench.ask({ cmd: 'start' });
status = await bench.phase('failed', 30);
check('missing database: never silently replaced with an empty one', status.message.includes('disparu') && !existsSync(`${data}/db`), status.message);
renameSync(`${data}/ailleurs`, `${data}/db`);

rmSync(`${data}/db/global/pg_control`);
await bench.ask({ cmd: 'start' });
status = await bench.phase('failed', 60);
check('destroyed database: failure reported', status.message.length > 0, status.message.slice(0, 160));
status = await refuse();
check('destroyed database: restore refused without explicit consent', status.blockedRestore === backup.name && status.blockedSettings === false && asides().length === 0);
const result = await bench.outcome({ cmd: 'restore', name: backup.name, replace: true });
check('with this consent, database rebuilt from the backup', result.good && (await bench.albums()) === 'Holidays', `${result.text} (${result.seconds})`);
check('damaged database set aside, never erased', asides().length === 1 && asides()[0].startsWith('db.illisible-'), asides().join(', '));
await bench.quit();
finish();