import { generateKeyPairSync, randomBytes } from 'node:crypto';
import type { Page } from '@playwright/test';
import { PASSWORD, expect, expectAccessible, panels, takePicture, test } from './panel.ts';

function keyPair() {
  const { d = '', x = '' } = generateKeyPairSync('x25519').privateKey.export({ format: 'jwk' });
  const standard = (text: string) => Buffer.from(text, 'base64url').toString('base64');
  return { privateKey: standard(d), publicKey: standard(x) };
}

async function createAccount(page: Page, panel: string) {
  await page.goto(panel);
  await expect(page).toHaveURL(`${panel}/setup/1`);
  await expectAccessible(page);
  await page.getByLabel('Username').fill('admin');
  await page.getByLabel('Password', { exact: true }).fill('short');
  await page.getByLabel('Repeat password').fill('short');
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByLabel('Password', { exact: true })).toBeFocused();
  await expect(page.getByText(/at least 12/).first()).toBeVisible();
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD);
  await page.getByLabel('Repeat password').fill(PASSWORD);
  await page.getByRole('button', { name: 'Create account' }).click();
  await expect(page.getByRole('heading', { name: 'Do you already use wg-easy?' })).toBeVisible();
  await expectAccessible(page);
}

test('a new server is ready after three steps', async ({ page }) => {
  await createAccount(page, panels.new);
  await takePicture(page, 'setup-2');
  await page.getByRole('button', { name: 'Start fresh' }).click();
  await expect(page.getByRole('heading', { name: 'Where do devices find' })).toBeVisible();
  await expect(page.locator('datalist option[value="192.0.2.80"]')).toHaveCount(1);
  await expectAccessible(page);
  await page.getByLabel('Address').fill('vpn.example.com');
  await page.getByRole('button', { name: 'Finish' }).click();
  await expect(page.getByText('There are no clients yet.')).toBeVisible();
  await takePicture(page, 'empty');
});

test('a server moves over from version 14', async ({ page }) => {
  await createAccount(page, panels.moving);
  const [server, laptop] = [keyPair(), keyPair()];
  const backup = {
    server: { ...server, address: '10.8.0.1' },
    clients: {
      one: {
        name: 'Old laptop',
        address: '10.8.0.2',
        ...laptop,
        preSharedKey: randomBytes(32).toString('base64'),
        createdAt: '2024-01-01T00:00:00.000Z',
        updatedAt: '2024-01-01T00:00:00.000Z',
        enabled: true,
      },
    },
  };
  const file = (contents: string) => ({
    name: 'wg0.json',
    mimeType: 'application/json',
    buffer: Buffer.from(contents),
  });
  await page.getByLabel('Old configuration file').setInputFiles(file('not a backup'));
  await page.getByRole('button', { name: 'Bring it along' }).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await page.getByLabel('Old configuration file').setInputFiles(file(JSON.stringify(backup)));
  await page.getByRole('button', { name: 'Bring it along' }).click();
  await expect(page.getByRole('button', { name: 'Old laptop' })).toBeVisible();
});
