import { poll } from './api.ts';
import { session } from './session.svelte.ts';
import { Meter } from './traffic.ts';
import type { ClientOutline } from './types.ts';

export const PAUSE = 2_000;

export interface LiveClient extends ClientOutline {
  isConnected: boolean;
  /** Bytes per second, as the client sees it. The newest comes last. */
  downloads: readonly number[];
  uploads: readonly number[];
}

/** All clients and their traffic, for as long as a page shows them. */
class Live {
  clients = $state.raw<LiveClient[]>([]);
  hasLoaded = $state(false);
  isInterrupted = $state(false);
  /** On the clock of `performance.now()`. */
  measuredAt = 0;
  #meter = new Meter();
  #viewers = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** Returns what ends it. */
  watch(): () => void {
    this.#viewers += 1;
    if (this.#viewers === 1) void this.#repeat();
    return () => {
      this.#viewers -= 1;
      if (this.#viewers === 0) clearTimeout(this.#timer);
    };
  }

  async refresh(): Promise<void> {
    try {
      const { clients } = await poll<{ clients: ClientOutline[] }>('/api/client/overview');
      this.measuredAt = performance.now();
      this.clients = this.#meter.measure(clients, this.measuredAt, Date.now());
      this.hasLoaded = true;
      this.isInterrupted = false;
    } catch (error) {
      this.isInterrupted = !session.hasEnded(error);
    }
  }

  async #repeat(): Promise<void> {
    if (!document.hidden) await this.refresh();
    clearTimeout(this.#timer);
    if (this.#viewers > 0) this.#timer = setTimeout(() => void this.#repeat(), PAUSE);
  }
}

export const live = new Live();

export const downloadOf = (client: LiveClient): number => client.downloads.at(-1) ?? 0;
export const uploadOf = (client: LiveClient): number => client.uploads.at(-1) ?? 0;
export const trafficOf = (client: LiveClient): number => downloadOf(client) + uploadOf(client);
