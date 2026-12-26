import type { Page } from '@playwright/test';
import { DESIGNS, SCREENS, choose, expect, panels, signIn, test } from './panel.ts';
import { movements, watch } from './movements.ts';

// The test browser hides scroll bars by default, but people see them come and go.
test.use({ launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] } });

const FRAME = ['header', 'header b', 'header a', 'main nav a', 'main h1', '.sheet'];
const SERVER = ['Hooks', 'Client defaults', 'General', 'Security log', 'Interface'];
const ACCOUNT = ['Sign-in', 'Sessions', 'Appearance', 'Profile'];

for (const design of DESIGNS) {
  for (const [screen, viewport] of Object.entries(SCREENS)) {
    test(`nothing jumps between pages in ${design}, on a ${screen}`, async ({ browser }) => {
      test.setTimeout(60_000);
      const context = await browser.newContext({ viewport });
      await signIn(context, panels.shared);
      await choose(context, panels.shared, { design });
      const page = await context.newPage();
      await answerSlowly(page);
      await page.goto(panels.shared);
      const visit = async (name: string) => {
        await page.getByRole('link', { name, exact: true }).click();
        await page.waitForTimeout(250);
      };
      await expect(page.getByText(/[1-9].* MB\/s/).first()).toBeVisible();
      await watch(page, ['header', 'header b', 'header a']);
      for (const name of ['Server', 'Account', 'Clients', 'Server']) await visit(name);
      expect(await movements(page)).toEqual([]);

      await watch(page, FRAME);
      for (const name of [...SERVER, 'Account', ...ACCOUNT, 'Server']) await visit(name);
      expect(await movements(page)).toEqual([]);
      await context.close();
    });
  }

  test(`the lists of pages stay in place after scrolling in ${design}`, async ({ browser }) => {
    const context = await browser.newContext({ viewport: { width: 1280, height: 600 } });
    await signIn(context, panels.shared);
    await choose(context, panels.shared, { design });
    const page = await context.newPage();
    await page.goto(`${panels.shared}/admin/config`);
    await expect(page.getByText('For every client')).toBeVisible();
    await watch(page, [design === 'ledger' ? 'header a' : 'main nav a']);
    await page.mouse.move(900, 600);
    await page.mouse.wheel(0, 300);
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(50);
    await page.getByRole('link', { name: 'Interface', exact: true }).click();
    await expect(page.getByText('Network device')).toBeVisible();
    expect(await movements(page)).toEqual([]);
    await context.close();
  });

  test(`live numbers move nothing in ${design}`, async ({ browser }) => {
    const context = await browser.newContext({ viewport: SCREENS.desktop });
    await signIn(context, panels.shared);
    await choose(context, panels.shared, { design, tide_view: 'list' });
    const page = await context.newPage();
    await page.goto(panels.shared);
    await expect(page.getByText(/[1-9].* MB\/s/).first()).toBeVisible();
    await watch(page, ['main h1', 'th', 'select', '.map', 'aside', 'aside .button', '.speeds div']);
    await page.waitForTimeout(8000);
    expect(await movements(page)).toEqual([]);
    await context.close();
  });

  test(`choosing something moves nothing else in ${design}`, async ({ browser }) => {
    const context = await browser.newContext({ viewport: SCREENS.desktop });
    await signIn(context, panels.shared);
    await choose(context, panels.shared, { design, tide_view: 'list' });
    const page = await context.newPage();
    await page.goto(panels.shared);
    await expect(page.getByText(/[1-9].* MB\/s/).first()).toBeVisible();
    await watch(page, [
      'header a',
      'main h1',
      'aside',
      '.map',
      '.server',
      '.speeds',
      '.bar select',
      '.statuses button',
      '.views button',
    ]);
    if (design === 'orbit') {
      const clients = page.locator('.client');
      for (const index of [0, 1, 2]) await clients.nth(index).click();
      await page.getByRole('button', { name: 'Server', exact: true }).click();
    } else {
      for (const name of ['Connected', 'All']) {
        await page.getByRole('button', { name, exact: true }).click();
        await page.waitForTimeout(100);
      }
    }
    expect(await movements(page)).toEqual([]);
    await context.close();
  });
}

test('the sign-in form appears at once and complete', async ({ page }) => {
  await answerSlowly(page);
  await page.goto(`${panels.shared}/login`);
  await watch(page, ['h1', '.door']);
  await expect(page.getByLabel('Password')).toBeVisible();
  await page.getByRole('button', { name: 'Appearance' }).click();
  await expect(page.getByLabel('Theme')).toBeVisible();
  expect(await movements(page)).toEqual([]);
});

/** Real connections need time, in which something is shown as well. */
async function answerSlowly(page: Page): Promise<void> {
  await page.route('**/api/**', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 80));
    await route.continue();
  });
}
