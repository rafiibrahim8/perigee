import AxeBuilder from '@axe-core/playwright';
import { type BrowserContext, type Page, expect, test as base } from '@playwright/test';

export const PASSWORD = 'correct horse battery';
export const DESIGNS = ['orbit', 'ledger', 'tide'] as const;
export const THEMES = ['dark', 'light'] as const;
export const SCREENS = {
  desktop: { width: 1440, height: 900 },
  phone: { width: 390, height: 844 },
} as const;

/** The panels that `tests/interface` starts. */
export const panels = {
  shared: at(4000),
  crowded: at(4001),
  new: at(4002),
  unprotected: at(4003),
  moving: at(4004),
  orbit: at(4010),
  ledger: at(4011),
  tide: at(4012),
  server: at(4013),
  account: at(4014),
  sessions: at(4015),
  door: at(4016),
};

function at(port: number): string {
  return `http://localhost:${port}`;
}

/** Every page must be free of errors, and of anything the policy had to stop. */
export const test = base.extend<{ complaints: string[] }>({
  complaints: [
    async ({ context }, use) => {
      const complaints: string[] = [];
      context.on('console', (message) => {
        // Refusals of the panel are part of some tests.
        const isRefusal = message.text().startsWith('Failed to load resource');
        if (message.type() === 'error' && !isRefusal) complaints.push(message.text());
      });
      context.on('weberror', (error) => complaints.push(error.error().message));
      await use(complaints);
      expect(complaints).toEqual([]);
    },
    { auto: true },
  ],
});

export async function signIn(
  context: BrowserContext,
  panel: string,
  username = 'admin',
  password = PASSWORD,
): Promise<void> {
  const data = { username, password, remember: false };
  const reply = await context.request.post(`${panel}/api/auth/password`, { data });
  expect(await reply.json()).toEqual({ status: 'success' });
}

export async function choose(
  context: BrowserContext,
  panel: string,
  look: { design?: string; theme?: string; i18n_redirected?: string; tide_view?: string },
): Promise<void> {
  const cookies = Object.entries(look).map(([name, value]) => ({ name, value, url: panel }));
  await context.addCookies(cookies);
}

export async function expectAccessible(page: Page): Promise<void> {
  const { violations } = await new AxeBuilder({ page }).analyze();
  const problems = violations.map(({ id, nodes }) => [id, ...nodes.map((node) => node.html)]);
  expect(problems).toEqual([]);
}

export async function expectNoSidewaysScrolling(page: Page): Promise<void> {
  const excess = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(excess).toBeLessThanOrEqual(0);
}

/** For people. Nothing is compared with them. */
export async function takePicture(page: Page, name: string): Promise<void> {
  if (!process.env['SCREENSHOTS']) return;
  await page.screenshot({ path: `/pictures/${name}.png`, fullPage: true });
}

export { expect };
