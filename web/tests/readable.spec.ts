import type { Locator } from '@playwright/test';
import {
  DESIGNS,
  SCREENS,
  THEMES,
  choose,
  expect,
  panels,
  signIn,
  takePicture,
  test,
} from './panel.ts';
import { unreadableTexts } from './readability.ts';

const PAGES = [
  '/clients/1',
  '/admin/interface',
  '/admin/config',
  '/admin/hooks',
  '/admin/general',
  '/admin/log',
  '/me',
  '/me/sign-in',
  '/me/sessions',
  '/me/appearance',
];
const CONTROLS = 'a, button, select, input, tbody tr';

for (const design of DESIGNS) {
  for (const theme of THEMES) {
    test(`every text can be read in ${design}, ${theme}`, async ({ browser }) => {
      test.setTimeout(150_000);
      const context = await browser.newContext({
        viewport: SCREENS.desktop,
        reducedMotion: 'reduce',
      });
      await choose(context, panels.crowded, { design, theme });
      const page = await context.newPage();
      const problems = new Set<string>();
      const look = async (name: string, within: Locator = page.locator('body')) => {
        for (const problem of await unreadableTexts(page)) problems.add(`${name}: ${problem}`);
        for (const control of await differentControls(within)) {
          await control.hover({ force: true, timeout: 1000 });
          const found = await unreadableTexts(page, control);
          for (const problem of found) problems.add(`${name}, pointed at: ${problem}`);
        }
        await page.mouse.move(0, 0);
      };

      await page.goto(`${panels.crowded}/login`);
      await expect(page.getByLabel('Password')).toBeVisible();
      await page.getByRole('button', { name: 'Appearance' }).click();
      await look('login');
      await takePicture(page, `door-${design}-${theme}`);
      await signIn(context, panels.crowded);
      await page.goto(panels.crowded);
      await expect(page.getByText(/[1-9].* [kM]B\/s/).first()).toBeVisible();
      await look('start');
      if (design === 'orbit') {
        await page.locator('.client').first().click();
        await look('client on the map', page.getByRole('complementary'));
      } else {
        if (design === 'tide') {
          await page.locator('li').nth(1).hover();
          for (const problem of await unreadableTexts(page)) problems.add(`other row: ${problem}`);
          await page.getByRole('button', { name: 'List' }).click();
        }
        await page.getByRole('row').nth(2).getByRole('checkbox').check();
        await look('list');
      }
      for (const path of PAGES) {
        await page.goto(panels.crowded + path);
        await expect(page.getByRole('main')).toBeVisible();
        await expect(page.getByText('Loading…')).toHaveCount(0);
        await look(path);
      }
      await page.goto(`${panels.crowded}/admin/hooks`);
      await page.getByRole('textbox').first().fill('echo');
      await look('unsaved changes', page.getByRole('region'));
      await page.getByRole('link', { name: 'Account' }).click();
      await look('question', page.getByRole('dialog'));
      expect([...problems]).toEqual([]);
      await context.close();
    });
  }
}

/** One of each kind, because the others look the same. */
async function differentControls(within: Locator): Promise<Locator[]> {
  const controls = within.locator(CONTROLS);
  const kinds = await controls.evaluateAll((elements) =>
    elements.map((element) => {
      const { color, backgroundColor, visibility } = getComputedStyle(element);
      const isShown = element.checkVisibility() && visibility === 'visible';
      if (!isShown || element.matches('.skip')) return '';
      const state = ['aria-current', 'aria-pressed', 'aria-checked', 'disabled'];
      const states = state.map((name) => element.getAttribute(name));
      const parent = element.parentElement?.className;
      return [element.tagName, element.className, parent, color, backgroundColor, ...states].join();
    }),
  );
  const isFirst = (kind: string, index: number) => kind !== '' && kinds.indexOf(kind) === index;
  return kinds.flatMap((kind, index) => (isFirst(kind, index) ? [controls.nth(index)] : []));
}
