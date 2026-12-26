import { ask, poll, read } from './api.ts';
import { session } from './session.svelte.ts';
import type { ClientDefaults, TunnelState } from './types.ts';

const PAUSE = 10_000;

/** Whether the VPN itself works, for as long as a page shows it. */
class Tunnel {
  state = $state.raw<TunnelState>();
  /** Where clients connect to. Only administrators may know. */
  address = $state.raw<{ host: string; port: number }>();
  #viewers = 0;
  #timer: ReturnType<typeof setTimeout> | undefined;

  /** Returns what ends it. */
  watch(): () => void {
    this.#viewers += 1;
    if (this.#viewers === 1) {
      void this.#repeat();
      void this.learnAddress();
    }
    return () => {
      this.#viewers -= 1;
      if (this.#viewers === 0) clearTimeout(this.#timer);
    };
  }

  /** The list of clients already says when the panel cannot be reached. */
  async refresh(): Promise<void> {
    try {
      this.state = await poll<TunnelState>('/api/tunnel');
    } catch (error) {
      session.hasEnded(error);
    }
  }

  async learnAddress(): Promise<void> {
    if (!session.isAdministrator) return;
    try {
      const { host, port } = await read<ClientDefaults>('/api/admin/userconfig');
      this.address = { host, port };
    } catch (error) {
      session.hasEnded(error);
    }
  }

  async restart(): Promise<void> {
    try {
      await ask('POST', '/api/admin/interface/restart');
    } finally {
      await this.refresh();
    }
  }

  async #repeat(): Promise<void> {
    if (!document.hidden) await this.refresh();
    clearTimeout(this.#timer);
    if (this.#viewers > 0) this.#timer = setTimeout(() => void this.#repeat(), PAUSE);
  }
}

export const tunnel = new Tunnel();
