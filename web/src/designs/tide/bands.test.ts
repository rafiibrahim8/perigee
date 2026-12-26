import assert from 'node:assert/strict';
import { test } from 'node:test';
import { client } from '../../lib/testing.ts';
import { Bands, SHARED_TONE } from './bands.ts';

const busy = (id: number, speed: number) => client(id, { downloads: [speed], uploads: [0] });

test('the busiest clients have a colour, and the others share one', () => {
  const clients = [1, 2, 3, 4, 5, 6].map((id) => busy(id, id * 10));
  const [others, ...bands] = new Bands().choose(clients);
  assert.deepEqual(others, { id: undefined, tone: SHARED_TONE, speeds: [30] });
  assert.deepEqual(new Set(bands.map(({ id }) => id)), new Set([3, 4, 5, 6]));
});

test('a colour stays with its client', () => {
  const bands = new Bands();
  const toneOf = (id: number, speeds: number[]) =>
    bands
      .choose(speeds.map((speed, index) => busy(index + 1, speed)))
      .find((band) => band.id === id)?.tone;
  const tone = toneOf(1, [50, 40, 30, 20]);
  assert.equal(toneOf(1, [1, 40, 30, 20]), tone);
  assert.equal(toneOf(1, [5, 40, 30, 0, 20]), tone);
});

test('clients without traffic are no waves', () => {
  assert.deepEqual(new Bands().choose([busy(1, 0), client(2)]), []);
});
