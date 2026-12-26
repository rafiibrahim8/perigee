import assert from 'node:assert/strict';
import { test } from 'node:test';
import { client } from './testing.ts';
import { Meter, REMEMBERED_SPEEDS, isConnected, sumOf } from './traffic.ts';

test('speeds come from two readings of the counters', () => {
  const meter = new Meter();
  const [first] = meter.measure([client(1, { transferRx: 100, transferTx: 1000 })], 0, 0);
  assert.deepEqual(first?.downloads, []);
  const [second] = meter.measure([client(1, { transferRx: 300, transferTx: 5000 })], 2000, 0);
  assert.deepEqual(second?.downloads, [2000]);
  assert.deepEqual(second?.uploads, [100]);
});

test('counters that start again do not make negative speeds', () => {
  const meter = new Meter();
  meter.measure([client(1, { transferTx: 5000 })], 0, 0);
  const [after] = meter.measure([client(1, { transferTx: 10 })], 1000, 0);
  assert.deepEqual(after?.downloads, [0]);
});

test('counters that were unknown for a moment do not look like a flood', () => {
  const meter = new Meter();
  const speeds = [5000, null, 5000, 6000].map((transferTx, second) => {
    const [measured] = meter.measure([client(1, { transferTx })], second * 1000, 0);
    return measured?.downloads.at(-1);
  });
  assert.deepEqual(speeds, [undefined, 0, 0, 1000]);
});

test('only recent speeds are remembered, and only of existing clients', () => {
  const meter = new Meter();
  for (let moment = 0; moment < 100; moment++) meter.measure([client(1)], moment * 1000, 0);
  const [after] = meter.measure([client(1)], 100_000, 0);
  assert.equal(after?.downloads.length, REMEMBERED_SPEEDS);
  meter.measure([], 101_000, 0);
  const [again] = meter.measure([client(1)], 102_000, 0);
  assert.deepEqual(again?.downloads, []);
});

test('a handshake within ten minutes means connected', () => {
  const now = Date.parse('2026-06-01T12:00:00Z');
  const at = (latestHandshakeAt: string | null, enabled = true) =>
    isConnected(client(1, { latestHandshakeAt, enabled }), now);
  assert.equal(at('2026-06-01T11:50:01Z'), true);
  assert.equal(at('2026-06-01T11:50:00Z'), false);
  assert.equal(at('2026-06-01T11:59:00Z', false), false);
  assert.equal(at(null), false);
});

test('series of different length end at the same moment', () => {
  assert.deepEqual(sumOf([[1, 2, 3], [10]]), [1, 2, 13]);
  assert.deepEqual(sumOf([]), []);
});
