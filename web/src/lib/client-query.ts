import type { LiveClient } from './live.svelte.ts';

export const STATUSES = ['all', 'enabled', 'online', 'offline', 'disabled'] as const;
export const EXPIRIES = ['all', 'permanent', 'expiring', 'expired'] as const;
export const SORT_KEYS = [
  'name',
  'status',
  'address',
  'handshake',
  'download',
  'upload',
  'total',
  'expiry',
  'created',
] as const;
export type Status = (typeof STATUSES)[number];
export type Expiry = (typeof EXPIRIES)[number];
export type SortKey = (typeof SORT_KEYS)[number];

export interface ClientQuery {
  search: string;
  status: Status;
  expiry: Expiry;
  sortBy: SortKey;
  isDescending: boolean;
}

const SOON = 7 * 24 * 60 * 60 * 1000;
const inOrder = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

export function statusOf(client: LiveClient): Exclude<Status, 'all' | 'enabled'> {
  if (!client.enabled) return 'disabled';
  return client.isConnected ? 'online' : 'offline';
}

function hasStatus(client: LiveClient, status: Status): boolean {
  if (status === 'all') return true;
  return status === 'enabled' ? client.enabled : statusOf(client) === status;
}

function hasExpiry(client: LiveClient, expiry: Expiry, now: number): boolean {
  if (expiry === 'all') return true;
  if (client.expiresAt === null) return expiry === 'permanent';
  const remaining = Date.parse(client.expiresAt) - now;
  if (expiry === 'expired') return remaining <= 0;
  return expiry === 'expiring' && remaining > 0 && remaining <= SOON;
}

function matches(client: LiveClient, search: string): boolean {
  const wanted = search.trim().toLowerCase();
  const texts = [client.name, client.ipv4Address, client.ipv6Address];
  return texts.some((text) => text.toLowerCase().includes(wanted));
}

const newest = (speeds: readonly number[]) => speeds.at(-1) ?? 0;
const NEVER = Number.POSITIVE_INFINITY;

const VALUES: Record<Exclude<SortKey, 'name' | 'address'>, (client: LiveClient) => number> = {
  status: (client) => ['online', 'offline', 'disabled'].indexOf(statusOf(client)),
  // The most recent one comes first.
  handshake: (client) => (client.latestHandshakeAt ? -Date.parse(client.latestHandshakeAt) : NEVER),
  download: (client) => newest(client.downloads),
  upload: (client) => newest(client.uploads),
  total: (client) => (client.transferRx ?? 0) + (client.transferTx ?? 0),
  expiry: (client) => (client.expiresAt ? Date.parse(client.expiresAt) : NEVER),
  created: (client) => Date.parse(client.createdAt),
};

function compare(first: LiveClient, second: LiveClient, key: SortKey): number {
  if (key === 'name') return inOrder.compare(first.name, second.name);
  if (key === 'address') return inOrder.compare(first.ipv4Address, second.ipv4Address);
  const [one, other] = [VALUES[key](first), VALUES[key](second)];
  return one === other ? 0 : one < other ? -1 : 1;
}

/** Clients that are equal keep the order of their names. */
export function select(
  clients: readonly LiveClient[],
  query: ClientQuery,
  now = Date.now(),
): LiveClient[] {
  const direction = query.isDescending ? -1 : 1;
  return clients
    .filter((client) => hasStatus(client, query.status))
    .filter((client) => hasExpiry(client, query.expiry, now))
    .filter((client) => matches(client, query.search))
    .toSorted(
      (first, second) =>
        direction * compare(first, second, query.sortBy) || compare(first, second, 'name'),
    );
}
