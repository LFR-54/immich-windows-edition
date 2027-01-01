export function emit(event, data = {}) {
  process.stdout.write('@vitrine ' + JSON.stringify({ event, role: process.argv[2], ...data }) + '\n');
}
