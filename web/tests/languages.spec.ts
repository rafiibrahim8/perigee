import { readdirSync } from 'node:fs';
import {
  DESIGNS,
  SCREENS,
  choose,
  expect,
  expectNoSidewaysScrolling,
  panels,
  signIn,
  takePicture,
  test,
} from './panel.ts';

const LANGUAGES = readdirSync('src/texts').map((file) => file.replace('.json', ''));

for (const design of DESIGNS) {
  test(`every language fits on a phone in ${design}`, async ({ browser }) => {
    test.setTimeout(90_000);
    const context = await browser.newContext({ viewport: SCREENS.phone, reducedMotion: 'reduce' });
    await signIn(context, panels.shared);
    const page = await context.newPage();
    for (const language of LANGUAGES) {
      await choose(context, panels.shared, { design, i18n_redirected: language });
      for (const path of ['/', '/admin/interface', '/me/sign-in']) {
        await page.goto(panels.shared + path);
        await expect(page.locator('html')).toHaveAttribute('lang', language);
        await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
        await takePicture(page, `language-${language}-${design}${path.replaceAll('/', '-')}`);
        await test.step(`${language} ${path}`, () => expectNoSidewaysScrolling(page));
      }
    }
    await context.close();
  });
}
