import { tracingChannel } from 'node:diagnostics_channel';
import { BlockList } from 'node:net';

// This is the complete set the host may delegate. Unknown or broader ranges
// must never turn a malformed configuration into an unrestricted listener.
const networks = new Set(['10.0.0.0/8', '172.16.0.0/12', '192.168.0.0/16', '100.64.0.0/10']);

export function protectListeners(setting) {
  if (setting === undefined) return;
  const ranges = setting.split(',');
  if (ranges.some(range => !networks.has(range)) || new Set(ranges).size !== ranges.length) {
    throw new Error('Invalid VITRINE_NEAR');
  }
  const allowed = new BlockList();
  allowed.addAddress('127.0.0.1');
  for (const range of ranges) {
    const [address, bits] = range.split('/');
    allowed.addSubnet(address, Number(bits));
  }

  class Ingress extends BlockList {
    constructor(previous) {
      super();
      this.previous = previous;
    }

    check(address, family = 'ipv4') {
      return family !== 'ipv4' || !allowed.check(address, family) ||
        super.check(address, family) || Boolean(this.previous?.check(address, family));
    }
  }

  // Node 26.15.1, lib/net.js:onconnection checks server.blockList before
  // constructing the Socket. net.server.socket would be after 'connection'.
  // Install once, including subsequent maintenance/restart listeners.
  tracingChannel('net.server.listen').asyncStart.subscribe(({ server }) => {
    if (!(server.blockList instanceof Ingress)) server.blockList = new Ingress(server.blockList);
  });
}
