import type { Page } from '@playwright/test';

type Sides = Record<'left' | 'top' | 'width', number[]>;

declare global {
  interface Window {
    seen: Record<string, Sides> | undefined;
  }
}

/** Notes in every frame where things are. Starts anew each time. */
export async function watch(page: Page, selectors: readonly string[]): Promise<void> {
  await page.evaluate((selectors) => {
    const seen: Record<string, Sides> = (window.seen = {});
    const look = () => {
      if (window.seen !== seen) return;
      for (const selector of selectors)
        document.querySelectorAll<HTMLElement>(selector).forEach((element, index) => {
          if (!element.checkVisibility({ opacityProperty: true })) return;
          // Titles differ from page to page, and other pages have other links.
          const name = element.matches('a') ? element.innerText : index;
          const sides = (seen[`${selector} ${name}`] ??= { left: [], top: [], width: [] });
          const { left, top, width } = element.getBoundingClientRect();
          // People scroll such lines of links themselves.
          sides.left.push(left + (element.closest('nav, .sections')?.scrollLeft ?? 0));
          sides.top.push(top);
          if (!element.matches('h1')) sides.width.push(width);
        });
      requestAnimationFrame(look);
    };
    look();
  }, selectors);
}

/** Whatever was not always at the same place, for example `h1 0: top 20 44`. */
export async function movements(page: Page): Promise<string[]> {
  const seen = await page.evaluate(() => {
    const { seen } = window;
    window.seen = undefined;
    return seen ?? {};
  });
  return Object.entries(seen).flatMap(([name, sides]) =>
    Object.entries(sides).flatMap(([side, values]) => {
      const places = [...new Set(values.map((value) => Math.round(value * 10) / 10))];
      const distance = Math.max(...places) - Math.min(...places);
      return distance > 0.5 ? [`${name}: ${side} ${places.join(' ')}`] : [];
    }),
  );
}
