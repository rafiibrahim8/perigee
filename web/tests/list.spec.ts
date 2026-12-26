import type { Page } from '@playwright/test';
import {
  choose,
  expect,
  expectAccessible,
  expectNoSidewaysScrolling,
  panels,
  signIn,
  takePicture,
  test,
} from './panel.ts';

const panel = panels.crowded;
const rows = (page: Page) => page.getByRole('table').locator('tbody tr');

test('clients can be found, sorted and changed together', async ({ page, context }) => {
  await choose(context, panel, { design: 'ledger' });
  await signIn(context, panel);
  await page.goto(panel);
  await expect(rows(page)).toHaveCount(25);
  await expect(page.getByText('1 to 25 of 120 clients')).toBeVisible();

  await page.getByRole('button', { name: 'Next' }).click();
  await expect(page.getByText('26 to 50 of 120 clients')).toBeVisible();
  await page.getByRole('button', { name: 'Address' }).click();
  await expect(page.getByText('1 to 25 of 120 clients')).toBeVisible();
  await page.getByRole('button', { name: 'Name', exact: true }).click();
  await page.getByLabel('Per page').selectOption('100');
  await expect(rows(page)).toHaveCount(100);

  const firstSwitch = rows(page).first().getByRole('switch');
  await firstSwitch.click();
  await expect(firstSwitch).toHaveAttribute('aria-checked', 'false');
  await firstSwitch.click();
  await expect(firstSwitch).toHaveAttribute('aria-checked', 'true');

  await page.keyboard.press('/');
  await expect(page.getByRole('searchbox')).toBeFocused();
  await page.keyboard.type('home nas');
  await expect(rows(page)).toHaveCount(17);
  await page.getByRole('button', { name: 'Name' }).click();
  await expect(rows(page).first()).toContainText('Home NAS 17');

  await page.getByRole('checkbox', { name: /page/ }).check();
  await expect(page.getByText('17 selected')).toBeVisible();
  await expectAccessible(page);
  await page.getByRole('button', { name: 'Turn off' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Turn off' }).click();
  await expect(page.getByText('Turned off 17 clients')).toBeVisible();
  await expect(rows(page).getByText('Off')).toHaveCount(17);

  await page.getByRole('searchbox').fill('nobody is called this');
  await expect(page.getByText('No clients match.')).toBeVisible();
  await page.getByRole('button', { name: /clear/i }).click();
  await page.getByRole('button', { name: 'Off', exact: true }).click();
  await expect(page.getByText(/^1 to 34 of 34 clients$/)).toBeVisible();
});

for (const width of [390, 1440]) {
  test(`every client of a crowd can be reached in Orbit at ${width}`, async ({ page, context }) => {
    await page.setViewportSize({ width, height: 900 });
    await choose(context, panel, { design: 'orbit' });
    await signIn(context, panel);
    await page.goto(panel);
    await expect(page.getByRole('heading', { level: 1 })).toContainText('of 120');
    const places = page.locator('.map button.client');
    const counts = await places.evaluateAll((all) =>
      all.map((place) => Number(place.querySelector('i')?.textContent || 1)),
    );
    expect(counts.reduce((sum, count) => sum + count, 0)).toBe(120);
    await takePicture(page, `crowd-orbit-${width}`);
    await page.locator('.map button.client', { hasText: 'clients' }).first().click();
    const member = page.getByRole('complementary').getByRole('listitem').first();
    const name = (await member.locator('span').textContent()) ?? '';
    await member.getByRole('button').click();
    await expect(page.getByRole('complementary').getByRole('heading')).toHaveText(name);
    await expectNoSidewaysScrolling(page);
  });
}

test('Tide leads to the whole list', async ({ page, context }) => {
  await choose(context, panel, { design: 'tide' });
  await signIn(context, panel);
  await page.goto(panel);
  await page.getByRole('button', { name: 'Show all 120 clients' }).click();
  await expect(page.getByText('of 120 clients')).toBeVisible();
  await takePicture(page, 'crowd-tide-list');
  await page.reload();
  await expect(rows(page).first()).toBeVisible();
});
