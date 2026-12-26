import assert from 'node:assert/strict';
import { test } from 'node:test';
import { Arrangement, type Orbiter, distanceOf } from './arrangement.ts';

const LARGE = { letter: 1.1, height: 6.7, longestName: 18 };
const PHONE = { letter: 1.9, height: 11.6, longestName: 14 };

const orbiter = (id: number, secondsSinceHandshake?: number): Orbiter => ({
  id,
  name: `Device ${id}`,
  secondsSinceHandshake,
});
const crowd = (count: number) =>
  Array.from({ length: count }, (_, index) => orbiter(index + 1, index * 37));

test('the rings are where the map draws them', () => {
  assert.equal(distanceOf(0), 14);
  assert.equal(distanceOf(600), 28);
  assert.equal(distanceOf(86_400), 38);
  assert.equal(distanceOf(1e9), 45);
  assert.equal(distanceOf(undefined), 45);
  assert.ok(distanceOf(100) > distanceOf(99));
});

test('every client is on the map exactly once, however many there are', () => {
  for (const count of [0, 1, 5, 60, 1000]) {
    for (const scale of [LARGE, PHONE]) {
      const places = new Arrangement().arrange(crowd(count), scale);
      const ids = places.flatMap((place) => place.ids).toSorted((one, other) => one - other);
      assert.deepEqual(
        ids,
        crowd(count).map(({ id }) => id),
      );
      for (const { x, y } of places) assert.ok(x > 0 && x < 100 && y > 0 && y < 100);
    }
  }
});

test('a few clients all have a place of their own', () => {
  const places = new Arrangement().arrange(crowd(12), LARGE);
  assert.equal(places.length, 12);
});

test('names of rings stay readable', () => {
  const rings = [{ y: 24.5, name: '10 minutes' }];
  for (const { x, y, ids } of new Arrangement().arrange(crowd(300), LARGE, rings)) {
    const isBeside = Math.abs(x - 50) > 5.5 + 1;
    const isAway = Math.abs(y - LARGE.height / 4 - 24.5) >= (LARGE.height * 2) / 3;
    assert.ok(isBeside || isAway, `${ids[0]} at ${x}, ${y}`);
  }
});

test('clients stay where they are when another one leaves', () => {
  const arrangement = new Arrangement();
  const before = arrangement.arrange(crowd(12), LARGE);
  const after = arrangement.arrange(crowd(12).slice(1), LARGE);
  assert.deepEqual(after, before.slice(1));
});
