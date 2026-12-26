// Runs inside the wg-easy source container and records what the original
// answers. The Rust tests replay these recordings.
import { writeFileSync } from 'node:fs';

import isCidr from 'is-cidr';
import { isIP } from 'is-ip';
import { parseCidr } from 'cidr-tools';
import { test } from 'vitest';

import {
  generateClientConfig,
  generateServerConfig,
  generateTunnelConfig,
} from '#server/features/vpn/configuration';
import {
  assertSubnetCapacity,
  getGatewayAddress,
  isClientAddress,
  nextIPFromUsedAddresses,
  normalizeAddress,
  normalizePrefix,
} from '#server/utils/ip';
import { parseRoutingTableId } from '#shared/utils/routingTable';

const SEED = 20261224;
const random = seededRandom(SEED);

function seededRandom(seed: number) {
  let state = seed;
  return () => {
    state = (state + 0x6d2b79f5) | 0;
    let mixed = Math.imul(state ^ (state >>> 15), 1 | state);
    mixed = (mixed + Math.imul(mixed ^ (mixed >>> 7), 61 | mixed)) ^ mixed;
    return ((mixed ^ (mixed >>> 14)) >>> 0) / 4294967296;
  };
}

const integer = (min: number, max: number) =>
  min + Math.floor(random() * (max - min + 1));
const pick = <T>(choices: readonly T[]) => choices[integer(0, choices.length - 1)]!;
const maybe = <T>(value: () => T) => (random() < 0.5 ? value() : null);

function save(name: string, recording: unknown) {
  writeFileSync(`/recorded/${name}.json`, JSON.stringify(recording, null, 1) + '\n');
}

function answerOrNull<T>(ask: () => T) {
  try {
    return ask();
  } catch {
    return null;
  }
}

const ipv4 = () => [0, 0, 0, 0].map(() => pick([0, 1, 10, 127, 192, 255, integer(0, 255)])).join('.');
const ipv6 = () => {
  const groups = Array.from({ length: 8 }, () => (random() < 0.55 ? 0 : integer(0, 65535)));
  return groups.map((group) => group.toString(16).padStart(random() < 0.3 ? 4 : 1, '0')).join(':');
};

test('addresses', () => {
  const written = [
    '::', '::1', '1::', '::ffff:192.0.2.1', '::ffff:c000:201', 'FD00::B',
    '1:0:0:2:0:0:0:3', '1:0:0:2:3:0:0:4', '1:0:2:3:4:5:6:7', '0:0:1:1:1:1:0:0',
    ...Array.from({ length: 60 }, ipv4),
    ...Array.from({ length: 120 }, ipv6),
  ];
  save('addresses', written.map((text) => ({ text, normalized: normalizeAddress(text) })));
});

test('subnets', () => {
  const written = [
    '10.8.0.0/24', '10.8.0.15/24', '10.8.0.0/31', '10.8.0.0/32', '10.8.0.128/29', '10.8.0.131/29',
    '0.0.0.0/0', '::/0', 'fd00::8/125', 'FD00::B/125', '::ffff:192.0.2.3/125', 'fd00::/128',
    'fdcc:ad94:bacf:61a4::cafe:0/112', '192.0.2.7', '2001:db8::7',
    ...Array.from({ length: 80 }, () => `${ipv4()}/${integer(1, 32)}`),
    ...Array.from({ length: 80 }, () => `${ipv6()}/${integer(1, 128)}`),
  ].filter((text) => !/^(255\.){3}255(\/32)?$/.test(text));
  save('subnets', written.map((text) => {
    const cidr = parseCidr(text);
    const used = new Set<string>();
    const assigned = [];
    for (let i = 0; i < 3; i++) {
      const next = answerOrNull(() => nextIPFromUsedAddresses(cidr, used));
      if (next === null) {
        break;
      }
      used.add(next);
      assigned.push(next);
    }
    const candidates = [normalizeAddress(cidr.ip), getGatewayAddress(cidr), ...assigned];
    const other = cidr.version === 4 ? 'fd00::/64' : '10.0.0.0/8';
    const fits = (count: number) =>
      answerOrNull(() => {
        const [ipv4Cidr, ipv6Cidr] = cidr.version === 4 ? [text, other] : [other, text];
        assertSubnetCapacity({ ipv4Cidr, ipv6Cidr }, count);
        return true;
      }) ?? false;
    return {
      text,
      network: normalizePrefix(text),
      gateway: getGatewayAddress(cidr),
      prefix: cidr.prefix,
      assigned,
      assignable: candidates.map((address) => ({ address, allowed: isClientAddress(address, cidr) })),
      fits: [0, 1, 2, 5, 253, 254].map((count) => ({ count, fits: fits(count) })),
    };
  }));
});

test('recognition of written values', () => {
  const texts = [
    '', ' ', '1', '1.2.3', '1.2.3.4', '1.2.3.4.5', '01.2.3.4', '256.1.1.1', '1.2.3.4 ', '1.2.3.4/', '1.2.3.4/0',
    '1.2.3.4/00', '1.2.3.4/08', '1.2.3.4/32', '1.2.3.4/33', '1.2.3.4/-1', '1.2.3.4/+8', '1.2.3.4/2 4',
    '::', '::/0', '::/129', '::1/128', ':::', '1::2::3', 'fe80::1%eth0', 'fe80::1%eth0/64', '[::1]', '::ffff:1.2.3.4',
    '::ffff:1.2.3.4/96', '12345::', 'g::', '1:2:3:4:5:6:7:8', '1:2:3:4:5:6:7:8:9', 'example.com', '1.2.3.4\n', '١.٢.٣.٤',
  ];
  save('recognition', texts.map((text) => ({ text, isIp: isIP(text), isCidr: isCidr(text) !== 0 })));
  const tables = ['0', '7', '08', '0100', '254', '4294967295', '4294967296', '99999999999999999999', '-1', '', 'auto', '1.0'];
  save('routing-tables', tables.map((text) => ({ text, id: parseRoutingTableId(text) ?? null })));
});

const KEYS = [
  'JPJ2DWzJbwrRkY6cPbZaJasL6bHQOM6J2Ollx4D/OHU=',
  'yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=',
  'xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=',
];
const number = (max: number) => pick([null, 0, integer(1, max)]);
const range = () => pick([null, '30', '4-8']);
const text = () => pick([null, '', '<b 0xdeadbeef>']);
const toggle = () => pick([null, true, false]);
const hook = () =>
  pick(['', 'echo {{interface}} {{port}}', 'a\nb\r\nc\rd', '{{ipv4Cidr}} {{ipv6Cidr}} {{device}} {{uiPort}}', '{{unknown}} {{{port}}} {{ port }} {{port', '{{{{port}}}} {{a{{port}} é{{device}}']);

const peerObfuscation = () => ({
  jC: number(128), jMin: number(1279), jMax: number(1280),
  i1: text(), i2: text(), i3: text(), i4: text(), i5: text(),
  contentPaddingAddition: range(), rekeyAfterTime: range(), rekeyTimeout: range(),
  rejectAfterTime: range(), keepaliveTimeout: range(), maxHandshakeAttempts: range(),
  disableCookies: toggle(),
});
const hooks = () => ({ preUp: hook(), postUp: hook(), preDown: hook(), postDown: hook() });

const network = () => ({
  name: pick(['wg0', 'home_vpn']), device: 'eth0', port: integer(1, 65535),
  privateKey: KEYS[0], publicKey: KEYS[1],
  ipv4Cidr: pick(['10.8.0.0/24', '10.8.0.15/24', '172.16.4.9/30']),
  ipv6Cidr: pick(['fd00::/64', 'fd00::f/64', 'fdcc:ad94:bacf:61a4::cafe:0/112']),
  mtu: pick([null, 1280, 1420, 1420.5]), routingTable: pick(['auto', 'off', '51820']),
  s1: number(1132), s2: number(1132), s3: number(1132), s4: number(1132),
  h1: range(), h2: range(), h3: range(), h4: range(),
  headerProtectionKey: maybe(() => KEYS[2]), randomTrailers: toggle(),
  ...peerObfuscation(), enabled: true, firewallEnabled: false,
});
const client = (id: number) => ({
  id, userId: 1, interfaceId: 'wg0', name: pick(['Laptop', 'Télé 📺', 'a (b)']), enabled: random() < 0.8,
  ipv4Address: `10.8.0.${id + 1}`, ipv6Address: `fd00::${id + 1}`,
  privateKey: maybe(() => KEYS[0]), publicKey: pick(KEYS), preSharedKey: maybe(() => KEYS[2]), expiresAt: null,
  allowedIps: pick([null, ['10.0.0.0/8'], ['0.0.0.0/0', '::/0']]), dns: pick([null, [], ['1.1.1.1', 'example.test']]),
  serverAllowedIps: pick([[], ['192.168.1.0/24', 'fd01::/64'], ['0.0.0.0/0']]), firewallIps: null,
  serverEndpoint: pick([null, 'vpn.example.com:51820']), persistentKeepalive: pick([0, 25]), mtu: pick([null, 1380]),
  ...peerObfuscation(), ...hooks(),
});
const defaults = () => ({
  host: pick(['vpn.example.com', '203.0.113.9', '2001:db8::1', '[2001:db8::1]']), port: integer(1, 65535),
  defaultAllowedIps: ['0.0.0.0/0', '::/0'], defaultDns: pick([[], ['1.1.1.1', '2606:4700:4700::1111']]),
});

test('configuration files', () => {
  save('configurations', Array.from({ length: 150 }, () => {
    const input = {
      interface: network(), hooks: hooks(), defaults: defaults(),
      clients: Array.from({ length: integer(1, 3) }, (_, index) => client(index + 1)),
      amnezia: random() < 0.5, ipv6: random() < 0.6, uiPort: 51821,
    };
    const options = { amnezia: input.amnezia, enableIpv6: input.ipv6, uiPort: String(input.uiPort) };
    const { interface: saved, clients } = input as any;
    return {
      input,
      server: generateServerConfig(saved, input.hooks as any, clients, options),
      tunnel: generateTunnelConfig(saved, clients, '0xca6c', options),
      clients: clients.map((entry: any) => generateClientConfig(saved, input.defaults as any, entry, options)),
    };
  }));
});
