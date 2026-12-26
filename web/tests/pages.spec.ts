import {
  DESIGNS,
  SCREENS,
  THEMES,
  choose,
  expect,
  expectAccessible,
  expectNoSidewaysScrolling,
  panels,
  signIn,
  takePicture,
  test,
} from './panel.ts';

const PAGES = {
  clients: '/',
  client: '/clients/1',
  interface: '/admin/interface',
  config: '/admin/config',
  hooks: '/admin/hooks',
  general: '/admin/general',
  log: '/admin/log',
  profile: '/me',
  'sign-in': '/me/sign-in',
  sessions: '/me/sessions',
  appearance: '/me/appearance',
} as const;

for (const design of DESIGNS) {
  for (const theme of THEMES) {
    for (const [screen, viewport] of Object.entries(SCREENS)) {
      test(`every page in ${design}, ${theme}, on a ${screen}`, async ({ browser, complaints }) => {
        test.setTimeout(90_000);
        const context = await browser.newContext({ viewport, reducedMotion: 'reduce' });
        context.on('console', (message) => {
          if (message.type() === 'error') complaints.push(message.text());
        });
        await choose(context, panels.shared, { design, theme });
        const page = await context.newPage();
        const look = async (name: string, path: string) => {
          await page.goto(panels.shared + path);
          await expect(page.getByRole('main')).toBeVisible();
          await expect(page.getByText('Loading…')).toHaveCount(0);
          // Two answers make the first speed.
          if (path === '/') await expect(page.getByText(/[1-9].* MB\/s/).first()).toBeVisible();
          await takePicture(page, `${name}-${design}-${theme}-${screen}`);
          await expectAccessible(page);
          await expectNoSidewaysScrolling(page);
        };
        await look('login', '/login');
        await signIn(context, panels.shared);
        for (const [name, path] of Object.entries(PAGES)) {
          await test.step(name, () => look(name, path));
        }
        await context.close();
      });
    }
  }
}
