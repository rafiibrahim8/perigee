import assert from 'node:assert/strict';
import { test } from 'node:test';
import { type ClientQuery, select } from './client-query.ts';
import { client } from './testing.ts';

const NOW = Date.parse('2026-06-01T00:00:00Z');
const EVERYONE: ClientQuery = {
  search: '',
  status: 'all',
  expiry: 'all',
  sortBy: 'name',
  isDescending: false,
};
const people = [
  client(1, { name: 'phone 10', isConnected: true, downloads: [1, 5], transferRx: 7 }),
  client(2, { name: 'Phone 9', ipv4Address: '10.8.0.40', expiresAt: '2026-06-03T00:00:00Z' }),
  client(3, { name: 'laptop', enabled: false, expiresAt: '2026-05-01T00:00:00Z' }),
  client(4, { name: 'router', ipv4Address: '10.8.0.5', ipv6Address: 'fdcc::AB' }),
];
const ids = (query: Partial<ClientQuery>) =>
  select(people, { ...EVERYONE, ...query }, NOW).map(({ id }) => id);

test('names are in the order that people expect', () => {
  assert.deepEqual(ids({}), [3, 2, 1, 4]);
  assert.deepEqual(ids({ isDescending: true }), [4, 1, 2, 3]);
});

test('names and addresses can be searched', () => {
  assert.deepEqual(ids({ search: ' PHONE ' }), [2, 1]);
  assert.deepEqual(ids({ search: '10.8.0.4' }), [3, 2]);
  assert.deepEqual(ids({ search: 'fdcc::ab' }), [4]);
  assert.deepEqual(ids({ search: 'nobody' }), []);
});

test('clients can be filtered by status', () => {
  assert.deepEqual(ids({ status: 'enabled' }), [2, 1, 4]);
  assert.deepEqual(ids({ status: 'online' }), [1]);
  assert.deepEqual(ids({ status: 'offline' }), [2, 4]);
  assert.deepEqual(ids({ status: 'disabled' }), [3]);
});

test('clients can be filtered by when their access ends', () => {
  assert.deepEqual(ids({ expiry: 'permanent' }), [1, 4]);
  assert.deepEqual(ids({ expiry: 'expiring' }), [2]);
  assert.deepEqual(ids({ expiry: 'expired' }), [3]);
});

test('every column can be sorted, and equal clients keep the order of their names', () => {
  assert.deepEqual(ids({ sortBy: 'address' }), [1, 3, 4, 2]);
  assert.deepEqual(ids({ sortBy: 'status' }), [1, 2, 4, 3]);
  assert.deepEqual(ids({ sortBy: 'download', isDescending: true }), [1, 3, 2, 4]);
  assert.deepEqual(ids({ sortBy: 'total', isDescending: true }), [1, 3, 2, 4]);
  assert.deepEqual(ids({ sortBy: 'expiry' }), [3, 2, 1, 4]);
});

test('filters add up', () => {
  assert.deepEqual(ids({ search: 'phone', status: 'offline', expiry: 'expiring' }), [2]);
  assert.deepEqual(ids({ search: 'phone', status: 'disabled' }), []);
});
