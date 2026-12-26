import { ask, read, readFile } from './api.ts';
import { live } from './live.svelte.ts';
import type { ClientDetails, ClientSettings, OneTimeLink } from './types.ts';

export type BulkAction = 'enable' | 'disable' | 'delete';

const MOST_AT_ONCE = 100;
const SECRET_LINE = /^(PrivateKey|PresharedKey|HeaderProtectionKey) = .+$/gm;

export const pageOf = (id: number): string => `/clients/${id}`;
const addressOf = (id: number, part = ''): string => `/api/client/${id}${part}`;
export const downloadAddress = (id: number): string => addressOf(id, '/configuration');

async function changed(change: Promise<unknown>): Promise<void> {
  await change;
  await live.refresh();
}

export const readClient = (id: number): Promise<ClientDetails> => read(addressOf(id));

export async function addClient(form: {
  name: string;
  expiresAt: string | null;
  publicKey: string;
}): Promise<number> {
  const { clientId } = await ask<{ clientId: number }>('POST', '/api/client', form);
  await live.refresh();
  return clientId;
}

export const saveClient = (id: number, settings: ClientSettings): Promise<void> =>
  changed(ask('POST', addressOf(id), settings));

export const deleteClient = (id: number): Promise<void> => changed(ask('DELETE', addressOf(id)));

export const allowClient = (id: number, isAllowed: boolean): Promise<void> =>
  changed(ask('POST', addressOf(id, isAllowed ? '/enable' : '/disable')));

export async function changeClients(action: BulkAction, ids: readonly number[]): Promise<void> {
  try {
    for (let start = 0; start < ids.length; start += MOST_AT_ONCE) {
      const clientIds = ids.slice(start, start + MOST_AT_ONCE);
      await ask('POST', '/api/client/bulk', { action, clientIds });
    }
  } finally {
    await live.refresh();
  }
}

export const rotateKeyPair = (id: number) => ask('POST', addressOf(id, '/rotateKeyPair'));
export const createPresharedKey = (id: number) => ask('POST', addressOf(id, '/preSharedKey'));
export const removePresharedKey = (id: number) => ask('DELETE', addressOf(id, '/preSharedKey'));

export const replacePublicKey = (id: number, currentPublicKey: string, publicKey: string) =>
  ask('PUT', addressOf(id, '/publicKey'), { currentPublicKey, publicKey });

export const keepKeyOnDevice = (id: number, currentPublicKey: string, publicKey: string) =>
  ask('PUT', addressOf(id, '/keyMode'), { mode: 'device', currentPublicKey, publicKey });

export const manageKey = (id: number, currentPublicKey: string) =>
  ask('PUT', addressOf(id, '/keyMode'), { mode: 'managed', currentPublicKey });

export const createOneTimeLink = (id: number): Promise<OneTimeLink> =>
  ask('POST', addressOf(id, '/generateOneTimeLink'));

export async function readConfiguration(id: number): Promise<string> {
  return (await readFile(downloadAddress(id))).text();
}

export const withoutKeys = (configuration: string, replacement: string): string =>
  configuration.replace(SECRET_LINE, (_, name: string) => `${name} = ${replacement}`);
