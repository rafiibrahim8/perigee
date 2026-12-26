// Records databases before and after the original upgrades them, and what its
// client list answers.
import { cpSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';

import { createClient, type Client } from '@libsql/client';
import { drizzle } from 'drizzle-orm/libsql';
import { migrate } from 'drizzle-orm/libsql/migrator';
import { test } from 'vitest';

import * as schema from '#db/schema';
import { createStore } from '#db/store';
import {
  clientExpiryFilters,
  clientSortFields,
  clientStatusFilters,
} from '#shared/utils/clientList';

const MIGRATIONS = '/app/server/database/migrations';
const journal = JSON.parse(readFileSync(`${MIGRATIONS}/meta/_journal.json`, 'utf8'));
const LATEST = journal.entries.length;
const NOW = Date.parse('2026-12-24T12:00:00.000Z');

function migrationsUpTo(stage: number) {
  const folder = `/tmp/migrations-${stage}`;
  cpSync(MIGRATIONS, folder, { recursive: true });
  mkdirSync(`${folder}/meta`, { recursive: true });
  const entries = journal.entries.slice(0, stage);
  writeFileSync(`${folder}/meta/_journal.json`, JSON.stringify({ ...journal, entries }));
  return folder;
}

async function dump(connection: Client) {
  const objects = await connection.execute(
    'SELECT type, name, sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type DESC, name'
  );
  const tables: Record<string, { columns: string[]; rows: unknown[][] }> = {};
  for (const { type, name } of objects.rows) {
    if (type === 'table') {
      const { columns, rows } = await connection.execute(`SELECT * FROM "${name}" ORDER BY rowid`);
      tables[String(name)] = { columns, rows: rows.map((row) => columns.map((_, index) => row[index])) };
    }
  }
  const [mode] = (await connection.execute('PRAGMA journal_mode')).rows;
  return { journalMode: mode!.journal_mode, objects: objects.rows.map(({ name, sql }) => ({ name, sql })), tables };
}

async function seed(connection: Client, stage: number) {
  await connection.execute('PRAGMA foreign_keys = ON');
  const nullable = stage >= 11 ? null : '';
  await connection.batch([
    `INSERT INTO users_table (username, password, email, name, role, totp_key, totp_verified, enabled)
     VALUES ('admin', '$argon2id$x', 'a@example.test', 'Administrator', 1, NULL, 0, 1),
            ('owner', '$argon2id$y', NULL, 'Owner', 2, 'SECRET', 1, 0)`,
    `UPDATE hooks_table SET pre_up = 'echo wg0 "it''s" wg01'`,
    `UPDATE interfaces_table SET mtu = 1420.5, private_key = 'private', public_key = 'public'`,
    `UPDATE user_configs_table SET host = 'vpn.example.test', default_dns = '[]'`,
  ]);
  for (let id = 1; id <= 5; id++) {
    await connection.execute({
      sql: `INSERT INTO clients_table (user_id, interface_id, name, ipv4_address, ipv6_address, private_key, public_key,
              pre_shared_key, expires_at, allowed_ips, server_allowed_ips, persistent_keepalive, mtu, dns, server_endpoint, enabled, post_up)
            VALUES (?, 'wg0', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
      args: [
        id % 2 ? 1 : 2, `Client ${id} 📺`, `10.8.0.${id + 1}`, `fdcc:ad94:bacf:61a4::cafe:${id + 1}`, id === 2 ? nullable ?? '' : `private-${id}`,
        `public-${id}`, id === 3 ? nullable : `shared-${id}`, id === 4 ? '2027-01-01' : null, id === 1 ? '["10.0.0.0/8"]' : null,
        id === 5 ? '["192.168.1.0/24"]' : '[]', id, id === 1 ? 1380.5 : 1420, id === 2 ? '["9.9.9.9"]' : null, id === 3 ? 'a:1' : null, id % 2, `echo wg0 ${id}`,
      ],
    });
  }
  await connection.batch([
    `INSERT INTO one_time_links_table (id, one_time_link, expires_at) VALUES (1, 'abcdefgh', '2026-12-24T12:00:00.000Z')`,
    'DELETE FROM clients_table WHERE id = 5',
  ]);
}

test('upgrades', async () => {
  const upgrades = [];
  // The first two migrations were released together, and the original cannot
  // continue from a database that has only the first one.
  const stages = [0, ...Array.from({ length: LATEST - 1 }, (_, index) => index + 2)];
  for (const stage of stages) {
    const connection = createClient({ url: `file:/tmp/stage-${stage}.db` });
    const db = drizzle({ client: connection, schema });
    if (stage > 0) {
      await migrate(db, { migrationsFolder: migrationsUpTo(stage) });
      await seed(connection, stage);
    }
    const before = await dump(connection);
    await migrate(db, { migrationsFolder: MIGRATIONS });
    upgrades.push({ stage, before, after: await dump(connection) });
    connection.close();
  }
  writeFileSync('/recorded/upgrades.json', JSON.stringify(upgrades) + '\n');
});

test('client list', async () => {
  const connection = createClient({ url: 'file:/tmp/list.db' });
  const db = drizzle({ client: connection, schema });
  await migrate(db, { migrationsFolder: MIGRATIONS });
  await seed(connection, LATEST);
  const names = ['alpha', 'Alpha', 'beta', '100%', 'under_score', 'Éclair', 'zed', 'alphabet'];
  const expiries = [
    null, null, '2026-12-24', '2026-12-25', '2026-12-31', '2027-06-01', '2020-01-01',
    '2026-12-24T12:00:00.000Z', '2026-12-24T13:30:00+02:00', '2026-12-31T12:00:00.000Z', '2026-12-31T12:00:00.001Z',
  ];
  for (let index = 0; index < 44; index++) {
    await connection.execute({
      sql: `INSERT INTO clients_table (user_id, interface_id, name, ipv4_address, ipv6_address, public_key, server_allowed_ips,
              persistent_keepalive, enabled, expires_at, created_at)
            VALUES (?, 'wg0', ?, ?, ?, ?, '[]', 0, ?, ?, ?)`,
      args: [
        index % 3 ? 1 : 2, names[index % names.length]!, `10.${8 + (index % 3)}.${(index * 7) % 5}.${200 - index}`, `fd00::${(index + 16).toString(16)}`,
        `key-${index}`, index % 4 ? 1 : 0, expiries[index % expiries.length]!, `2026-0${1 + (index % 9)}-01 00:00:00`,
      ],
    });
  }
  const database = await dump(connection);
  const store = createStore(db, 'wg0');
  const online = ['key-1', 'key-2', 'key-4', 'key-17', 'public-1', 'unknown'];
  const answers = [];
  const ask = async (query: Record<string, unknown>, userId?: number) => {
    const full = { page: 1, pageSize: 25, ...query };
    const page = await store.clients.getPage(full as any, userId, online, NOW);
    answers.push({
      query: Object.fromEntries(Object.entries(full).map(([key, value]) => [key, String(value)])),
      userId: userId ?? null, ids: page.clients.map(({ id }) => id), total: page.total, page: page.page,
    });
  };
  for (const status of clientStatusFilters) {
    for (const expiry of clientExpiryFilters) {
      await ask({ status, expiry, pageSize: 100 });
      await ask({ status, expiry, pageSize: 100 }, 2);
    }
  }
  for (const sortBy of clientSortFields) {
    for (const sort of ['asc', 'desc']) {
      await ask({ sortBy, sort, pageSize: 100 });
      await ask({ sortBy, sort, pageSize: 7, page: 3 });
    }
  }
  for (const filter of ['', ' ', 'ALPHA', '%', '_', "'", 'éclair', 'Éclair', '10.8', 'fd00::1', '10.10.1', "' OR 1=1 --", '📺', ' alpha ']) {
    await ask({ filter, pageSize: 100 });
  }
  await ask({ page: 99, pageSize: 10 });
  await ask({ filter: 'nothing-like-this', page: 5 });
  writeFileSync('/recorded/client-list.json', JSON.stringify({ now: new Date(NOW).toISOString(), online, database, answers }) + '\n');
  connection.close();
});
