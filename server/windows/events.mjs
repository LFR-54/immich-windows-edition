export function emit(event, data = {}) {
  process.stdout.write('@iwe ' + JSON.stringify({ event, role: process.argv[2], ...data }) + '\n');
}
