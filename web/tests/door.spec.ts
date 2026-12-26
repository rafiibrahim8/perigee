import { PASSWORD, expect, expectAccessible, panels, signIn, test } from './panel.ts';

test('signing in and out', async ({ page }) => {
  await page.goto(panels.door);
  await expect(page).toHaveURL(/\/login$/);
  await page.getByLabel('Username').fill('admin');
  await page.getByLabel('Password').fill('wrong password');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(page.getByLabel('Password')).toHaveValue('');
  await expectAccessible(page);
  await page.getByLabel('Password').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('connected');
  await page.getByRole('link', { name: 'Account' }).click();
  await page.getByRole('button', { name: 'Sign out' }).click();
  await expect(page.getByRole('heading', { name: 'Sign in to Perigee' })).toBeVisible();
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Sign in to Perigee' })).toBeVisible();
});

test('unprotected connections get an explanation instead of a form', async ({ page }) => {
  const elsewhere = panels.unprotected.replace('localhost', 'panel.test');
  for (const path of ['/login', '/setup/1']) {
    await page.goto(elsewhere + path);
    await expect(page.getByText('This connection is not encrypted')).toBeVisible();
    await expect(page.getByLabel('Password')).toHaveCount(0);
  }
  await expectAccessible(page);
});

test('signing in on the computer itself needs no encryption', async ({ page }) => {
  await page.goto(`${panels.unprotected}/login`);
  await page.getByLabel('Username').fill('admin');
  await page.getByLabel('Password').fill(PASSWORD);
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { level: 1 })).toContainText('connected');
});

test('language and theme can be chosen before signing in', async ({ page }) => {
  await page.goto(`${panels.door}/login`);
  await page.getByRole('button', { name: 'Appearance' }).click();
  await page.getByLabel('Theme').selectOption('dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
  await page.getByLabel('Language').selectOption('de');
  await expect(page.locator('html')).toHaveAttribute('lang', 'de');
});

test('a page never acts for somebody else who signed in later', async ({ page, context }) => {
  await signIn(context, panels.door);
  await page.goto(`${panels.door}/me`);
  await expect(page.getByLabel('Name', { exact: true })).toBeVisible();
  await page.getByLabel('Name', { exact: true }).fill('Changed by mistake');
  await signIn(context, panels.door, 'helper');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByRole('heading', { level: 1 })).toContainText('connected');
  await page.goto(`${panels.door}/me`);
  await expect(page.getByText('Signed in as helper')).toBeVisible();
  await expect(page.getByLabel('Name', { exact: true })).not.toHaveValue('Changed by mistake');
});

test('an ended session leads to the login', async ({ page, context }) => {
  await signIn(context, panels.door);
  await page.goto(`${panels.door}/me`);
  await expect(page.getByLabel('Name', { exact: true })).toBeVisible();
  await context.clearCookies();
  await page.getByRole('link', { name: 'Sessions' }).click();
  await expect(page.getByRole('heading', { name: 'Sign in to Perigee' })).toBeVisible();
});

test('addresses that lead nowhere are explained', async ({ page, context }) => {
  await page.goto(`${panels.door}/api/auth/github/callback?code=1&state=2`);
  await expect(page.getByRole('heading', { name: 'That did not work' })).toBeVisible();
  await page.getByRole('link', { name: 'Go to the start' }).click();
  await expect(page).toHaveURL(/\/login/);
  await signIn(context, panels.door);
  await page.goto(`${panels.door}/nowhere`);
  await expect(page.getByText('There is no page at this address.')).toBeVisible();
});

test('the keyboard is enough', async ({ page, context }) => {
  await signIn(context, panels.door);
  await page.goto(panels.door);
  await expect(page.getByRole('heading', { level: 1 })).toContainText('connected');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Skip to' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('main')).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Server', exact: true })).toBeFocused();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('complementary').getByRole('switch')).toBeVisible();
});

test('a panel that stops answering says so and recovers', async ({ page, context }) => {
  await signIn(context, panels.door);
  await page.goto(panels.door);
  await expect(page.getByRole('heading', { level: 1 })).toContainText('connected');
  await context.setOffline(true);
  await expect(page.getByText('This page tries again by itself.')).toBeVisible();
  await context.setOffline(false);
  await expect(page.getByText('This page tries again by itself.')).toHaveCount(0);
});
