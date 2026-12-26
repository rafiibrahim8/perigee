import type { Page } from '@playwright/test';
import { expect, expectAccessible, panels, signIn, test } from './panel.ts';

/** Shows how the interface treats answers that the panels here never give. */
async function change(page: Page, path: string, changes: object): Promise<void> {
  await page.route(`**${path}`, async (route) => {
    const response = await route.fetch();
    await route.fulfill({ response, json: { ...(await response.json()), ...changes } });
  });
}

const METHODS = {
  oauthEnabled: true,
  passwordDisabled: false,
  autoLaunchProvider: null,
  providers: {
    google: { enabled: true, friendlyName: 'Google' },
    oidc: { enabled: true, friendlyName: 'Our <b>office</b>' },
  },
};

test('other ways to sign in are offered, and one can begin by itself', async ({ page }) => {
  await change(page, '/api/auth/methods', { ...METHODS, passwordDisabled: true });
  await page.goto(`${panels.door}/login`);
  await expect(page.getByRole('link', { name: 'Continue with Google' })).toBeVisible();
  const office = page.getByRole('link', { name: 'Continue with Our <b>office</b>' });
  await expect(office).toHaveAttribute('href', '/api/auth/oidc');
  await expect(page.getByLabel('Password')).toHaveCount(0);
  await expectAccessible(page);

  await change(page, '/api/auth/methods', { ...METHODS, autoLaunchProvider: 'oidc' });
  await page.goto(`${panels.door}/login?auto_launch=false`);
  await expect(page.getByLabel('Password')).toBeVisible();
  const departure = page.waitForRequest('**/api/auth/oidc');
  await page.goto(`${panels.door}/login`).catch(() => undefined);
  await departure;
});

test('nothing begins by itself before the setup is complete', async ({ page }) => {
  await change(page, '/api/auth/methods', { ...METHODS, autoLaunchProvider: 'oidc' });
  await change(page, '/api/setup/status', { step: 3, done: false });
  await page.goto(`${panels.door}/login`);
  await expect(page.getByLabel('Password')).toBeVisible();
  await expect(page).toHaveURL(/\/login$/);
});

test('an account can be linked, but never loses its only way to sign in', async ({
  page,
  context,
}) => {
  await signIn(context, panels.shared);
  await change(page, '/api/auth/methods', METHODS);
  await page.goto(`${panels.shared}/me/sign-in`);
  await expect(page.getByRole('button', { name: 'Link Google' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Link Our <b>office</b>' })).toBeVisible();

  await change(page, '/api/session', { oauthProvider: 'google' });
  await page.reload();
  await expect(page.getByText('Linked with Google')).toBeVisible();
  await page.getByRole('button', { name: 'Unlink' }).click();
  const question = page.getByRole('dialog', { name: 'Unlink' });
  await expect(question).toContainText('no longer sign in with Google');
  await question.getByRole('button', { name: 'Cancel' }).click();

  await change(page, '/api/session', { oauthProvider: 'google', hasPassword: false });
  await page.reload();
  await expect(page.getByRole('button', { name: 'Unlink' })).toBeDisabled();
  await expectAccessible(page);
});

test('updates and AmneziaWG settings appear when there are any', async ({ page, context }) => {
  const update = { version: 'v99.0.0', changelog: 'Better <i>waves</i>' };
  await change(page, '/api/information', {
    isAwg: true,
    updateAvailable: true,
    latestRelease: update,
  });
  await signIn(context, panels.sessions);
  await page.goto(`${panels.sessions}/admin/general`);
  await expect(page.getByText('Better <i>waves</i>')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Version v99.0.0' })).toHaveAttribute(
    'href',
    'https://github.com/rafiibrahim8/perigee/releases/tag/v99.0.0',
  );

  await page.goto(`${panels.sessions}/clients/1`);
  // Off is written into the configuration, while not deciding leaves it out.
  const cookies = page.getByLabel('Disable cookies');
  await expect(cookies).toHaveValue('');
  await cookies.selectOption('Off');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByRole('button', { name: 'Save changes' })).toHaveCount(0);
  const saved = await context.request.get(`${panels.sessions}/api/client/1`);
  expect(await saved.json()).toMatchObject({ disableCookies: false });
  await expectAccessible(page);
});
