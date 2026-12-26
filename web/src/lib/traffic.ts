import type { LiveClient } from './live.svelte.ts';
import type { ClientOutline } from './types.ts';

/** Two minutes, because the page asks every two seconds. */
export const REMEMBERED_SPEEDS = 60;
/** Connected devices repeat their handshake much more often. */
const CONNECTED_FOR = 10 * 60 * 1000;

interface Reading {
  moment: number;
  /** Absent while the tunnel does not know the client. */
  received: number | null;
  sent: number | null;
  downloads: number[];
  uploads: number[];
}

/** Turns the counters of the tunnel into speeds. */
export class Meter {
  #readings = new Map<number, Reading>();

  /** `moment` only ever grows, unlike the clock that handshakes are measured with. */
  measure(clients: ClientOutline[], moment: number, now: number): LiveClient[] {
    const readings = clients.map((client) => [client.id, this.#next(client, moment)] as const);
    this.#readings = new Map(readings);
    return clients.map((client) => ({
      ...client,
      isConnected: isConnected(client, now),
      downloads: this.#readings.get(client.id)?.downloads ?? [],
      uploads: this.#readings.get(client.id)?.uploads ?? [],
    }));
  }

  #next(client: ClientOutline, moment: number): Reading {
    const { transferRx: received, transferTx: sent } = client;
    const previous = this.#readings.get(client.id);
    if (!previous) return { moment, received, sent, downloads: [], uploads: [] };
    const seconds = Math.max(moment - previous.moment, 1) / 1000;
    const extended = (speeds: number[], now: number | null, before: number | null) =>
      [...speeds, grownBy(now, before) / seconds].slice(-REMEMBERED_SPEEDS);
    return {
      moment,
      received,
      sent,
      // What the server sends is what the client downloads.
      downloads: extended(previous.downloads, sent, previous.sent),
      uploads: extended(previous.uploads, received, previous.received),
    };
  }
}

/** Counters start again when the tunnel does. */
function grownBy(now: number | null, before: number | null): number {
  return now === null || before === null ? 0 : Math.max(now - before, 0);
}

export function isConnected(client: ClientOutline, now: number): boolean {
  if (!client.enabled || !client.latestHandshakeAt) return false;
  return now - Date.parse(client.latestHandshakeAt) < CONNECTED_FOR;
}

/** Adds up speeds of several clients that end at the same moment. */
export function sumOf(series: readonly (readonly number[])[]): number[] {
  const length = Math.max(0, ...series.map((speeds) => speeds.length));
  const at = (speeds: readonly number[], index: number) =>
    speeds[speeds.length - length + index] ?? 0;
  return Array.from({ length }, (_, index) =>
    series.reduce((sum, speeds) => sum + at(speeds, index), 0),
  );
}
