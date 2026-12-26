// Records which values every form field accepts, changes or refuses.
import { readFileSync, writeFileSync } from 'node:fs';

import { test, vi } from 'vitest';
import type { ZodType } from 'zod';

import { validateZod } from '#server/http/validation';
import * as client from '#shared/contracts/client';
import * as general from '#shared/contracts/general';
import * as hooks from '#shared/contracts/hooks';
import * as network from '#shared/contracts/interface';
import * as user from '#shared/contracts/user';
import * as userConfig from '#shared/contracts/userConfig';

const english = JSON.parse(readFileSync('/app/i18n/locales/en.json', 'utf8'));

function translate(key: string, values: Record<string, unknown> = {}) {
  const text = key.split('.').reduce((node: any, part) => node?.[part], english);
  return typeof text === 'string'
    ? text.replace(/\{(\w+)\}/g, (_, name) => String(values[name]))
    : key;
}

vi.mock('#server/http/translation', () => ({
  useRequestTranslation: async () => translate,
}));

const KEY = 'JPJ2DWzJbwrRkY6cPbZaJasL6bHQOM6J2Ollx4D/OHU=';
const ZERO = 'A'.repeat(43) + '=';
const label63 = 'a'.repeat(63);

// An entry without a value leaves the field out.
const pool: { value?: unknown }[] = [
  {},
  ...[
    null, true, false, {}, [], [''], [5], [null], ['a', ''], ['__proto__'],
    -1, 0, 1, 2, 5, 11, 12, 100, 101, 128, 129, 1023, 1024, 1132, 1133, 1279, 1280, 1281, 9000, 9001, 65535, 65536,
    1.5, 1300.5, 1e21, -0.5,
    '', ' ', 'a', '5', '__proto__', 'constructor', 'prototype', 'x\ny', 'x\ty', 'x\u007fy', 'é', '📺',
    'elevenchars', 'twelve-chars', '📺📺📺📺📺📺', '123456', '12345', '1234567', '12345a', '１２３４５６',
    KEY, ` ${KEY} `, ZERO, KEY.slice(0, 43), KEY.slice(0, 42) + 'B=', `${KEY}\n`,
    '7', '4', '5-2147483647', '5-2147483648', '9-6', '7-7', '007', ' 1 0 - 2 0 ', '1-2-3', '-5', '65535', '65536', '0-0', '99999999999999999999',
    'auto', 'off', 'main', '254', '010', '08', '4294967295', '4294967296',
    'desc', 'asc', 'enabled', 'online', 'permanent', 'expiring', 'ipv4Address', 'expiresAt', 'disable', 'delete', 'setup', 'managed', 'device',
    '10.8.0.5', '10.8.0.05', '999.1.1.1', 'fd00::5', 'FD00::5', '::ffff:1.2.3.4', 'fe80::1%eth0', '10.0.0.0/8', '10.0.0.5/33', 'fd00::/64', 'fd00::/129',
    ['10.0.0.0/8', 'fd00::1'], ['10.0.0.1, 10.0.0.2'], ['0.0.0.0/0\nPostUp = id'], ['example.com'],
    ['10.0.0.1:80'], ['10.0.0.1:80/tcp'], ['10.0.0.1:80/UDP'], ['10.0.0.1/tcp'], ['10.0.0.0/8:443'], ['10.0.0.0/8:443/udp'], ['10.0.0.1:0'], ['10.0.0.1:65536/tcp'], ['10.0.0.1:080'],
    ['[::1]'], ['[::1]:80'], ['[::1]:80/tcp'], ['::1:80/tcp'], ['::1:80'], ['[fd00::/64]:80'], ['[10.0.0.1]:80'], ['[10.0.0.1]'], ['10.0.0.1;id'], ['10.0.0.1:80/tcp;id'], ['[::1'], ['::1]:80'], ['10.0.0.1:80/icmp'],
    'example.com:51820', 'example.com.:1', 'example.com', 'example.com:0', 'example.com:65536', 'example.com:000080', 'ex_ample.com:1', '-a.com:1', 'a-.com:1', 'a..b:1', '.:1',
    '1.2.3.4:51820', '1.2.3:1', '999.1.1.1:1', '[::1]:51820', '[fe80::1%eth0]:1', '[nope]:1', '::1:51820', 'a b:1', `${label63}.com:1`, `a${label63}.com:1`,
    `${[label63, label63, label63, 'a'.repeat(61)].join('.')}:1`, `${[label63, label63, label63, 'a'.repeat(62)].join('.')}:1`, 'example.com:1\n', 'http://a:1',
    '2026-12-24', '2026-02-29', '2028-02-29', '2100-02-29', '2000-02-29', '2026-13-01', '2026-04-31', '2026-1-1', '0000-01-01', '2026-12-24T10:00:00Z', '2026-12-24T10:00Z', '2026-12-24T10:00:00.123456Z',
    '2026-12-24T10:00:00', '2026-12-24T10:00:00+06:00', '2026-12-24T10:00:00+0600', '2026-12-24T10:00:00-23:59', '2026-12-24T10:00:00+24:00', '2026-12-24T24:00:00Z', '2026-12-24T23:59:60Z', '2026-12-24t10:00:00z', '2026-12-24 10:00:00Z', '2026-12-24T10:00:00.Z', '2026-12-24T10Z', '2026-12-24T10:00:00+06', '2026-02-29T10:00:00Z', '2026-12-24T10:00:00-00:00',
    'a@b.co', 'a@b.c', 'a@b', 'A.b+c_d-e\'f@sub.example.com', '.a@b.co', 'a.@b.co', 'a..b@c.co', 'a@-b.co', 'a@b-.co', 'a@b..co', 'a b@c.co', 'é@b.co', "'@b.co", "a'@b.co", 'a@b.co\n', 'a@1.23', 'a@@b.co', '@b.co', '-@b.co',
    [1, 2, 2], [0], [1.5], Array.from({ length: 101 }, (_, index) => index + 1), Array.from({ length: 100 }, () => 1),
  ].map((value) => ({ value })),
];

const awg = {
  jC: 5, jMin: 10, jMax: 1000, i1: null, i2: null, i3: null, i4: null, i5: null,
  contentPaddingAddition: null, rekeyAfterTime: null, rekeyTimeout: null, rejectAfterTime: null,
  keepaliveTimeout: null, maxHandshakeAttempts: null, disableCookies: null,
};
const hookFields = { preUp: '', postUp: '', preDown: '', postDown: '' };
const password = 'long-enough-password';
const interfaceFields = {
  device: 'eth0', port: 51820, mtu: 1420, routingTable: 'auto', ...awg, s1: 1, s2: 2, s3: 3, s4: 4,
  h1: null, h2: null, h3: null, h4: null, headerProtectionKey: null, randomTrailers: null,
  enabled: true, firewallEnabled: false,
};

const forms: Record<string, { schema: ZodType; base: Record<string, unknown> }> = {
  clientCreate: { schema: client.ClientCreateSchema, base: { name: 'Laptop', expiresAt: null } },
  clientQuery: {
    schema: client.ClientQuerySchema,
    base: { filter: 'a', sort: 'asc', status: 'all', expiry: 'all', sortBy: 'name', page: '1', pageSize: '25' },
  },
  clientBulk: { schema: client.ClientBulkSchema, base: { action: 'enable', clientIds: [1] } },
  clientPublicKey: { schema: client.ClientPublicKeySchema, base: { currentPublicKey: KEY, publicKey: KEY } },
  clientKeyMode: { schema: client.ClientKeyModeSchema, base: { mode: 'device', currentPublicKey: KEY, publicKey: KEY } },
  clientUpdate: {
    schema: client.ClientUpdateSchema,
    base: {
      name: 'Laptop', enabled: true, expiresAt: null, ipv4Address: '10.8.0.2', ipv6Address: 'fd00::2', ...hookFields,
      allowedIps: null, serverAllowedIps: [], firewallIps: null, mtu: 1420, ...awg, persistentKeepalive: 0,
      serverEndpoint: null, dns: null,
    },
  },
  interfaceUpdate: { schema: network.InterfaceUpdateSchema, base: interfaceFields },
  protectedInterfaceUpdate: {
    schema: network.DualStackInterfaceUpdateSchema,
    base: { ...interfaceFields, headerProtectionKey: KEY, s1: 12, s2: 12, s3: 12, s4: 12 },
  },
  interfaceCidr: { schema: network.InterfaceCidrUpdateSchema, base: { ipv4Cidr: '10.8.0.0/24', ipv6Cidr: 'fd00::/64' } },
  login: { schema: user.UserLoginSchema, base: { username: 'a', password, remember: true } },
  accountSetup: { schema: user.UserSetupSchema, base: { username: 'a', password, confirmPassword: password } },
  profile: { schema: user.UserUpdateSchema, base: { name: 'a', email: null } },
  passwordChange: {
    schema: user.UserUpdatePasswordSchema,
    base: { currentPassword: password, newPassword: password, confirmPassword: password },
  },
  totpCreate: { schema: user.UserUpdateTotpSchema, base: { type: 'create', code: '123456' } },
  totpDelete: { schema: user.UserUpdateTotpSchema, base: { type: 'delete', currentPassword: password } },
  verify2fa: { schema: user.Verify2faSchema, base: { totpCode: '123456' } },
  serverSetup: { schema: userConfig.UserConfigSetupSchema, base: { host: 'a', port: 1 } },
  clientDefaults: {
    schema: userConfig.UserConfigUpdateSchema,
    base: {
      port: 51820, defaultMtu: 1420, defaultPersistentKeepalive: 0, defaultGeneratePreSharedKey: true, defaultDns: [],
      defaultAllowedIps: ['0.0.0.0/0'], defaultJC: 5, defaultJMin: 10, defaultJMax: 1000, defaultI1: null, defaultI2: null,
      defaultI3: null, defaultI4: null, defaultI5: null, host: 'vpn.example.com',
    },
  },
  general: {
    schema: general.GeneralUpdateSchema,
    base: { sessionTimeout: 3600, metricsPrometheus: false, metricsJson: false, metricsPassword: null },
  },
  hooks: { schema: hooks.HooksUpdateSchema, base: hookFields },
};

test('forms', async () => {
  const recorded: Record<string, unknown> = {};
  for (const [name, { schema, base }] of Object.entries(forms)) {
    const validate = validateZod(schema, {} as any);
    const answer = (body: unknown) =>
      validate(body).then((data) => ({ data: data as any }), (error) => ({ message: String(error.message) }));
    const fields: Record<string, unknown> = {};
    for (const field of [...Object.keys(base), ...(name === 'clientCreate' ? ['publicKey'] : [])]) {
      const accepted: number[] = [];
      const changed: Record<number, unknown> = {};
      const refused: Record<string, number[]> = {};
      for (const [index, entry] of pool.entries()) {
        const body: Record<string, unknown> = { ...base };
        delete body[field];
        if ('value' in entry) {
          body[field] = entry.value;
        }
        const result = await answer(body);
        if ('message' in result) {
          (refused[result.message] ??= []).push(index);
        } else if (JSON.stringify(result.data[field]) === JSON.stringify(entry.value)) {
          accepted.push(index);
        } else {
          changed[index] = result.data[field] ?? null;
        }
      }
      fields[field] = { accepted, changed, refused };
    }
    const wholeBodies = [];
    for (const body of [null, [], 'text', 5, {}, Object.fromEntries(Object.keys(base).map((key) => [key, {}]))]) {
      wholeBodies.push({ body, answer: await answer(body) });
    }
    recorded[name] = { base, fields, wholeBodies };
  }
  writeFileSync('/recorded/forms.json', JSON.stringify({ english: english.validation, pool, forms: recorded }) + '\n');
}, 60_000);
