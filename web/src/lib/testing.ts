import type { LiveClient } from './live.svelte.ts';

/** A client for tests, of which only some things matter. */
export function client(id: number, more: Partial<LiveClient> = {}): LiveClient {
  return {
    id,
    endpoint: null,
    name: `client ${id}`,
    enabled: true,
    ipv4Address: `10.8.0.${id + 1}`,
    ipv6Address: `fdcc::${id + 1}`,
    hasPrivateKey: true,
    expiresAt: null,
    createdAt: '2026-01-01T00:00:00.000Z',
    latestHandshakeAt: null,
    transferRx: 0,
    transferTx: 0,
    isConnected: false,
    downloads: [],
    uploads: [],
    ...more,
  };
}
