import assert from 'node:assert/strict';
import { test } from 'node:test';
import { secondsOf, unitOf } from './duration.ts';

test('durations are shown in the largest unit that fits', () => {
  assert.equal(unitOf(3600), 'hours');
  assert.equal(unitOf(5400), 'minutes');
  assert.equal(unitOf(172_800), 'days');
  assert.equal(unitOf(0), 'minutes');
});

test('fractions become whole seconds', () => {
  assert.equal(secondsOf(1.5, 'hours'), 5400);
  assert.equal(secondsOf(0.001, 'minutes'), 1);
});
