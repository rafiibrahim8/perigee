import type { LiveClient } from '../../lib/live.svelte.ts';
import { sumOf } from '../../lib/traffic.ts';

/** Each of these colours belongs to one client. All others share the last band. */
export const TONES = ['--wave-1', '--wave-2', '--wave-3', '--wave-4'] as const;
export const SHARED_TONE = '--wave-rest';

export interface Band {
  id: number | undefined;
  tone: string;
  speeds: readonly number[];
}

const totalOf = (speeds: readonly number[]) => speeds.reduce((sum, value) => sum + value, 0);

/** A client keeps its colour for as long as it is one of the busiest. */
export class Bands {
  #owners: (number | undefined)[] = TONES.map(() => undefined);

  choose(clients: readonly LiveClient[]): Band[] {
    const series = clients
      .map((client) => ({ id: client.id, speeds: sumOf([client.downloads, client.uploads]) }))
      .map((client) => ({ ...client, total: totalOf(client.speeds) }))
      .filter((client) => client.total > 0)
      .toSorted((first, second) => second.total - first.total);
    const busiest = series.slice(0, TONES.length);
    const others = series.slice(TONES.length);
    this.#share(busiest.map((client) => client.id));
    const bands: Band[] = TONES.flatMap((tone, index) => {
      const owner = busiest.find((client) => client.id === this.#owners[index]);
      return owner ? [{ id: owner.id, tone, speeds: owner.speeds }] : [];
    });
    if (others.length === 0) return bands;
    const speeds = sumOf(others.map((client) => client.speeds));
    return [{ id: undefined, tone: SHARED_TONE, speeds }, ...bands];
  }

  #share(ids: readonly number[]): void {
    this.#owners = this.#owners.map((owner) =>
      owner !== undefined && ids.includes(owner) ? owner : undefined,
    );
    for (const id of ids) {
      if (this.#owners.includes(id)) continue;
      this.#owners[this.#owners.indexOf(undefined)] = id;
    }
  }
}
