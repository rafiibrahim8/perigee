import type { Locator, Page } from '@playwright/test';

interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}
interface Text {
  words: string;
  color: string;
  opacity: number;
  isLarge: boolean;
  box: Box;
}

/**
 * Compares every text with the pixels behind it, so pictures and layers count
 * as well. The limits are those of WCAG: 4.5, and 3 for large letters.
 */
export async function unreadableTexts(page: Page, within?: Locator): Promise<string[]> {
  const texts = await (within ?? page.locator('body')).evaluate(findTexts);
  if (texts.length === 0) return [];
  const part = around(texts);
  const picture = await pictureWithoutTexts(page, part);
  const measuring = await measuringPageOf(page);
  return measuring.evaluate(compare, { texts, part, picture: picture.toString('base64') });
}

/** Only this part has to be photographed. */
function around(texts: readonly Text[]): Box {
  const x = Math.max(0, Math.floor(Math.min(...texts.map(({ box }) => box.x))));
  const y = Math.max(0, Math.floor(Math.min(...texts.map(({ box }) => box.y))));
  const right = Math.ceil(Math.max(...texts.map(({ box }) => box.x + box.width)));
  const bottom = Math.ceil(Math.max(...texts.map(({ box }) => box.y + box.height)));
  return { x, y, width: right - x, height: bottom - y };
}

async function pictureWithoutTexts(page: Page, part: Box): Promise<Buffer> {
  // The policy of the panel forbids additional style sheets, except for scripts.
  await page.evaluate(() => {
    const invisible = new CSSStyleSheet();
    invisible.replaceSync('* { -webkit-text-fill-color: transparent !important }');
    document.adoptedStyleSheets = [invisible];
  });
  const picture = await page.screenshot({ clip: part });
  await page.evaluate(() => (document.adoptedStyleSheets = []));
  return picture;
}

const measuringPages = new WeakMap<Page, Page>();

/** A page of its own, because the policy of the panel forbids such pictures. */
async function measuringPageOf(page: Page): Promise<Page> {
  const known = measuringPages.get(page);
  if (known) return known;
  const created = await page.context().newPage();
  await page.bringToFront();
  measuringPages.set(page, created);
  return created;
}

function findTexts(root: Element): Text[] {
  const texts: Text[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const range = document.createRange();
  while (walker.nextNode()) {
    const words = walker.currentNode.textContent?.trim() ?? '';
    const element = walker.currentNode.parentElement;
    if (!words || !element?.checkVisibility({ visibilityProperty: true })) continue;
    if (element.closest('.spoken, .skip, option, :disabled')) continue;
    range.selectNodeContents(walker.currentNode);
    const box = range.getBoundingClientRect();
    const y = box.y + box.height / 2;
    // Something else lies above it, or it is outside of what is shown.
    const isUncovered = [box.left + 1, box.right - 1].every((x) => {
      const top = document.elementFromPoint(x, y);
      return top !== null && (element.contains(top) || top.contains(element));
    });
    if (!isUncovered) continue;
    const style = getComputedStyle(element);
    const size = parseFloat(style.fontSize);
    let opacity = 1;
    for (let part: Element | null = element; part; part = part.parentElement)
      opacity *= Number(getComputedStyle(part).opacity);
    texts.push({
      words: words.slice(0, 40),
      color: style.color,
      opacity,
      isLarge: size >= 24 || (size >= 18.66 && Number(style.fontWeight) >= 700),
      // Without the room above and below the letters.
      box: {
        x: box.x,
        y: box.y + box.height * 0.2,
        width: box.width,
        height: box.height * 0.6,
      },
    });
  }
  return texts;
}

async function compare({
  texts,
  part,
  picture,
}: {
  texts: Text[];
  part: Box;
  picture: string;
}): Promise<string[]> {
  const image = new Image();
  image.src = `data:image/png;base64,${picture}`;
  await image.decode();
  const canvas = new OffscreenCanvas(image.width, image.height);
  const brush = canvas.getContext('2d', { willReadFrequently: true });
  const dot = new OffscreenCanvas(1, 1).getContext('2d', { willReadFrequently: true });
  if (!brush || !dot) throw new Error('This browser cannot draw.');
  brush.drawImage(image, 0, 0);

  const colorOf = (name: string) => {
    dot.clearRect(0, 0, 1, 1);
    dot.fillStyle = name;
    dot.fillRect(0, 0, 1, 1);
    return [...dot.getImageData(0, 0, 1, 1).data];
  };
  const brightness = (color: number[]) => {
    const [red = 0, green = 0, blue = 0] = color.map((part) => {
      const share = part / 255;
      return share <= 0.04045 ? share / 12.92 : ((share + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
  };
  const contrast = (first: number[], second: number[]) => {
    const [dark = 0, light = 0] = [brightness(first), brightness(second)].sort((a, b) => a - b);
    return (light + 0.05) / (dark + 0.05);
  };

  return texts.flatMap(({ words, color, opacity, isLarge, box }) => {
    const [left, top] = [
      Math.max(0, Math.round(box.x - part.x)),
      Math.max(0, Math.round(box.y - part.y)),
    ];
    const width = Math.min(Math.round(box.width), image.width - left);
    const height = Math.min(Math.round(box.height), image.height - top);
    if (width < 1 || height < 1) return [];
    const { data } = brush.getImageData(left, top, width, height);
    const [red = 0, green = 0, blue = 0, alpha = 255] = colorOf(color);
    const share = (alpha / 255) * opacity;
    const contrasts: number[] = [];
    for (let index = 0; index < data.length; index += 4 * 7) {
      const behind = [...data.slice(index, index + 3)];
      const ink = [red, green, blue].map(
        (part, at) => part * share + (behind[at] ?? 0) * (1 - share),
      );
      contrasts.push(contrast(ink, behind));
    }
    // A thin line behind a text does not matter.
    const worst = contrasts.sort((a, b) => a - b)[Math.floor(contrasts.length * 0.05)] ?? 21;
    return worst < (isLarge ? 3 : 4.5) ? [`"${words}" ${worst.toFixed(1)}`] : [];
  });
}
