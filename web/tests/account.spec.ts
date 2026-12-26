import { createHmac } from 'node:crypto';
import type { Page } from '@playwright/test';
import { PASSWORD, expect, panels, signIn, test } from './panel.ts';

const NEW_PASSWORD = 'an even better battery';

function codeFor(key: string, moment = Date.now()): string {
  const bits = [...key]
    .map((letter) =>
      'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'.indexOf(letter).toString(2).padStart(5, '0'),
    )
    .join('');
  const bytes = bits.match(/.{8}/g)?.map((byte) => parseInt(byte, 2)) ?? [];
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(moment / 30_000)));
  const digest = createHmac('sha1', Buffer.from(bytes)).update(counter).digest();
  const start = (digest.at(-1) ?? 0) & 15;
  return String((digest.readUInt32BE(start) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}

async function fillLogin(page: Page, password: string) {
  await page.getByLabel('Username').fill('admin');
  await page.getByLabel('Password').fill(password);
  await page.getByRole('button', { name: 'Sign in' }).click();
}

test('passwords and two-factor sign-in', async ({ page, context }) => {
  const panel = panels.account;
  await signIn(context, panel);
  await page.goto(`${panel}/me/sign-in`);
  await page.getByLabel('Current password').fill(PASSWORD);
  await page.getByLabel('New password').fill(NEW_PASSWORD);
  await page.getByLabel('Repeat password').fill('something different');
  await page.getByRole('button', { name: 'Change password' }).click();
  await expect(page.getByLabel('Repeat password')).toHaveAttribute('aria-invalid', 'true');
  await page.getByLabel('Repeat password').fill(NEW_PASSWORD);
  await page.getByRole('button', { name: 'Change password' }).click();
  await expect(page.getByLabel('Current password')).toHaveValue('');

  await page.getByRole('button', { name: 'Turn on two-factor sign-in' }).click();
  const dialog = page.getByRole('dialog', { name: 'Turn on two-factor sign-in' });
  await expect(dialog.getByRole('img')).toBeVisible();
  const key = await dialog.getByLabel('Key').inputValue();
  await dialog.getByRole('textbox', { name: 'Code' }).fill('000000');
  await dialog.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('alert').first()).toBeVisible();
  // Each code works once, so this leaves the current one for signing in.
  await dialog.getByRole('textbox', { name: 'Code' }).fill(codeFor(key, Date.now() - 30_000));
  await dialog.getByRole('button', { name: 'Continue' }).click();
  await expect(page.getByRole('button', { name: 'Turn off two-factor sign-in' })).toBeVisible();

  await page.getByRole('button', { name: 'Sign out' }).first().click();
  await fillLogin(page, NEW_PASSWORD);
  await expect(page.getByRole('heading', { name: 'Enter the code from your app' })).toBeVisible();
  await page.getByLabel('Code').fill('000000');
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByText('That code is wrong')).toBeVisible();
  await page.getByLabel('Code').fill(codeFor(key, Date.now() + 30_000));
  await page.getByRole('button', { name: 'Sign in' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toContainText('clients are connected');

  await page.goto(`${panel}/me/sign-in`);
  await page.getByRole('button', { name: 'Turn off two-factor sign-in' }).click();
  await page.getByRole('dialog').getByLabel('Current password').fill(NEW_PASSWORD);
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /Turn off/ })
    .click();
  await expect(page.getByRole('button', { name: 'Turn on two-factor sign-in' })).toBeVisible();
});

test('other sessions can be ended', async ({ page, context, browser }) => {
  const panel = panels.sessions;
  const other = await browser.newContext();
  await signIn(other, panel);
  const elsewhere = await other.newPage();
  await elsewhere.goto(panel);
  await expect(elsewhere.getByRole('heading', { level: 1 })).toContainText('connected');

  await signIn(context, panel);
  await page.goto(`${panel}/me/sessions`);
  await page.getByRole('button', { name: 'Sign out everywhere else' }).click();
  await expect(page.getByRole('button', { name: 'Sign out everywhere else' })).toHaveCount(0);
  await expect(elsewhere.getByRole('heading', { name: 'Sign in to Perigee' })).toBeVisible();
  await other.close();
});

test('looks are remembered by the browser', async ({ page, context }) => {
  const panel = panels.sessions;
  await signIn(context, panel);
  await page.goto(`${panel}/me/appearance`);
  await page.getByRole('radio', { name: 'Tide' }).check();
  await page.getByLabel('Theme').selectOption('Light');
  await page.getByLabel('Language').selectOption('de');
  await expect(page.locator('html')).toHaveAttribute('lang', 'de');
  await page.reload();
  await expect(page.locator('html')).toHaveAttribute('data-design', 'tide');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  await expect(page.locator('html')).toHaveAttribute('lang', 'de');
});
