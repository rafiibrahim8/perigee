import type { Locator } from '@playwright/test';
import decode from 'qr/decode.js';
import { DESIGNS, choose, expect, panels, signIn, test } from './panel.ts';

for (const design of DESIGNS) {
  test(`a client from the first to the last day in ${design}`, async ({ page, context }) => {
    const panel = panels[design];
    await choose(context, panel, { design });
    await signIn(context, panel);
    await page.goto(panel);

    await page.getByRole('button', { name: 'Add client' }).click();
    const adding = page.getByRole('dialog', { name: 'Add client' });
    await adding.getByRole('button', { name: 'Add client' }).click();
    await expect(adding).toBeVisible();
    await adding.getByLabel('Name').fill('Tablet <b>1</b>');
    await adding.getByRole('button', { name: 'Add client' }).click();

    const code = page.getByRole('dialog', { name: 'Scan with the WireGuard app' });
    await expect(code.getByRole('img', { name: 'QR code for Tablet <b>1</b>' })).toBeVisible();
    await expectSharp(code.locator('canvas'));
    const image = page.waitForEvent('download');
    await code.getByRole('button', { name: 'Download image' }).click();
    expect((await image).suggestedFilename()).toMatch(/\.png$/);
    await page.keyboard.press('Escape');
    await expect(code).toBeHidden();

    if (design !== 'orbit') {
      await page.getByRole('link', { name: 'Edit Tablet' }).click();
    } else {
      await page.getByRole('button', { name: 'Tablet <b>1</b>', exact: true }).click();
      await page.getByRole('switch').click();
      await expect(page.getByRole('complementary')).toContainText('Off');
      await page.getByRole('switch').click();
      await expect(page.getByRole('complementary')).toContainText('Not connected');
      await page.getByRole('link', { name: 'Edit' }).click();
    }
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tablet <b>1</b>');

    const download = page.waitForEvent('download');
    await page.getByRole('link', { name: 'Download' }).click();
    expect((await download).suggestedFilename()).toBe('Tablet-b-1-b.conf');

    await page.getByLabel('Name').fill('Tablet');
    await page.getByLabel('IPv4 address').fill('10.8.0.2');
    await page.getByRole('button', { name: 'Save changes' }).click();
    await expect(page.getByRole('alert')).toBeVisible();
    await page.getByLabel('IPv4 address').fill('10.8.0.99');

    // Unsaved changes are not lost by accident.
    await page.getByRole('link', { name: 'Account' }).click();
    const leaving = page.getByRole('dialog', { name: 'Leave this page?' });
    await leaving.getByRole('button', { name: 'Stay here' }).click();
    await page.getByRole('button', { name: 'Save changes' }).click();
    await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tablet');
    await page.reload();
    await expect(page.getByLabel('IPv4 address')).toHaveValue('10.8.0.99');

    await page.getByRole('button', { name: 'Delete client' }).click();
    const question = page.getByRole('dialog');
    await expect(question).toContainText('Tablet loses access at once');
    await question.getByRole('button', { name: /Delete/ }).click();
    await expect(page).toHaveURL(`${panel}/`);
    await expect(page.getByText('MacBook Pro').first()).toBeVisible();
    await expect(page.getByText('Tablet', { exact: true })).toHaveCount(0);
  });
}

test('one-time links work without signing in, and wrong ones are explained', async ({
  page,
  context,
}) => {
  const panel = panels.door;
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await signIn(context, panel);
  await page.goto(`${panel}/clients/1`);
  let created = 0;
  page.on(
    'request',
    (request) => (created += request.url().endsWith('/generateOneTimeLink') ? 1 : 0),
  );
  await page.getByRole('button', { name: 'One-time link' }).click();
  const dialog = page.getByRole('dialog');
  // The page renews what it knows about the client meanwhile, but not the link.
  await page.waitForTimeout(4500);
  expect(created).toBe(1);
  await dialog.getByRole('button', { name: 'Copy' }).click();
  await expect(page.getByText('Copied')).toBeVisible();
  const address = await page.evaluate(() => navigator.clipboard.readText());
  expect(address).toContain(`${panel}/cnf/`);
  await context.clearCookies();
  const reply = await context.request.get(address);
  expect(await reply.text()).toContain('[Interface]');
  await page.goto(`${address}x`);
  await expect(page.getByRole('heading', { name: 'That did not work' })).toBeVisible();
});

test('keys can be replaced and moved to the device', async ({ page, context }) => {
  const panel = panels.door;
  await signIn(context, panel);
  await page.goto(`${panel}/clients/3`);
  const before = await page.getByText(/^[\w+/]{43}=$/).textContent();
  await page.getByRole('button', { name: 'Replace key pair' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Replace key pair' }).click();
  await expect(page.getByText('Keys changed')).toBeVisible();
  await expect(page.getByText(before ?? '')).toHaveCount(0);

  await page.getByRole('button', { name: 'Keep it on the device instead' }).click();
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /device instead/ })
    .click();
  await expect(page.getByText('Kept on the device.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'QR code' })).toHaveCount(0);

  await page.getByRole('button', { name: 'Add preshared key' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Add preshared key' }).click();
  await expect(page.getByRole('button', { name: 'Remove preshared key' })).toBeVisible();
});

test('half a date is not taken for no date', async ({ page, context }) => {
  const panel = panels.door;
  await signIn(context, panel);
  const address = `${panel}/api/client/2`;
  const client = await (await context.request.get(address)).json();
  const setExpiry = async (expiresAt: string | null) =>
    expect((await context.request.post(address, { data: { ...client, expiresAt } })).ok()).toBe(
      true,
    );
  const expiry = async () => (await (await context.request.get(address)).json()).expiresAt;
  const field = page.getByLabel('Expires');
  const save = page.getByRole('button', { name: 'Save changes' });
  const isIncomplete = () => field.evaluate((input: HTMLInputElement) => input.validity.badInput);

  const withSeconds = '2030-05-06T07:08:09.000Z';
  await setExpiry(withSeconds);
  await page.goto(`${panel}/clients/2`);
  await field.focus();
  await field.blur();
  await expect(save).toHaveCount(0);

  await field.focus();
  await page.keyboard.press('Delete');
  expect(await isIncomplete()).toBe(true);
  await save.click();
  await expect(page.getByText('Expiration must be a valid date')).toBeVisible();
  expect(await expiry()).toBe(withSeconds);
  await page.getByRole('button', { name: 'Discard' }).click();
  await expect(save).toHaveCount(0);
  expect(await field.inputValue()).toContain('2030-05-06');

  await field.fill('');
  await save.click();
  await expect(save).toHaveCount(0);
  expect(await expiry()).toBeNull();

  await field.focus();
  await page.keyboard.type('05');
  await field.blur();
  await save.click();
  await expect(page.getByText('Expiration must be a valid date')).toBeVisible();
  await page.getByRole('button', { name: 'Discard' }).click();
  await expect(save).toHaveCount(0);
  expect(await isIncomplete()).toBe(false);
});

test('people who are not administrators see only what they may do', async ({ page, context }) => {
  const panel = panels.shared;
  await signIn(context, panel, 'helper');
  await page.goto(panel);
  await expect(page.getByRole('heading', { name: '1 of 1 clients are connected' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Add client' })).toHaveCount(0);
  await expect(page.getByRole('navigation').getByRole('link', { name: 'Server' })).toHaveCount(0);
  await page.goto(`${panel}/clients/2`);
  await expect(page.getByLabel('Name')).toBeEnabled();
  await expect(page.getByLabel('IPv4 address')).toBeDisabled();
  await page.goto(`${panel}/admin/hooks`);
  await expect(page.getByText('There is no page at this address.')).toBeVisible();
});

test('QR codes are sharp on every screen', async ({ browser }) => {
  for (const deviceScaleFactor of [1, 1.25, 1.5, 3]) {
    const context = await browser.newContext({ deviceScaleFactor });
    await signIn(context, panels.shared);
    const page = await context.newPage();
    await page.goto(`${panels.shared}/clients/1`);
    await page.getByRole('button', { name: 'QR code' }).click();
    const canvas = page.getByRole('dialog').locator('canvas');
    await expectSharp(canvas);
    const contents = canvas.evaluate(readPixels).then((picture) => decode(picture));
    await expect(contents).resolves.toContain('PrivateKey = ');
    await context.close();
  }
});

/** Each pixel of the picture is one of the screen, so nothing gets blurred. */
async function expectSharp(canvas: Locator): Promise<void> {
  await expect(canvas).toBeVisible();
  await expect
    .poll(() =>
      canvas.evaluate((element: HTMLCanvasElement) =>
        Math.abs(element.getBoundingClientRect().width * devicePixelRatio - element.width),
      ),
    )
    .toBeLessThan(0.1);
}

function readPixels(canvas: SVGElement | HTMLElement) {
  if (!(canvas instanceof HTMLCanvasElement)) throw new Error('Not a picture');
  const { width, height } = canvas;
  const pixels = canvas.getContext('2d')?.getImageData(0, 0, width, height).data ?? [];
  return { width, height, data: Uint8Array.from(pixels) };
}
