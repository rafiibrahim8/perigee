import assert from 'node:assert/strict';
import { test } from 'node:test';
import decode from 'qr/decode.js';
import { squaresOf } from './qr-code.ts';

const CONFIGURATION = `[Interface]
PrivateKey = ${'k'.repeat(43)}=
Address = 10.8.0.2/32, fdcc:ad94:bacf:61a4::cafe:2/128
PostUp = echo "Küche 🏠"

[Peer]
PublicKey = ${'p'.repeat(43)}=
Endpoint = vpn.example.test:51820
`;

/** Shows the code to the reader with four pixels for each square. */
function read(squares: boolean[][]): string {
  const size = 4;
  const width = squares.length * size;
  const data = new Uint8Array(width * width * 4);
  for (let y = 0; y < width; y += 1)
    for (let x = 0; x < width; x += 1) {
      const isDark = squares[Math.floor(y / size)]?.[Math.floor(x / size)];
      data.set(isDark ? [0, 0, 0, 255] : [255, 255, 255, 255], (y * width + x) * 4);
    }
  return decode({ width, height: width, data });
}

test('a camera reads exactly what was drawn', () => {
  for (const contents of [CONFIGURATION, 'otpauth://totp/Perigee:admin?secret=ABCDEFGH'])
    assert.equal(read(squaresOf(contents) ?? []), contents);
});

test('long contents get less correction, and too long ones nothing', () => {
  assert.equal(read(squaresOf('a'.repeat(2900)) ?? []).length, 2900);
  assert.equal(squaresOf('a'.repeat(3000)), undefined);
});
