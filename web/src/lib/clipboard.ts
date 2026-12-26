import { act } from './act.ts';
import { messages } from './messages.svelte.ts';
import { paint } from './qr-code.ts';
import { t } from './texts.svelte.ts';

const PICTURE_SIZE = 1024;

export async function copyText(text: string): Promise<void> {
  try {
    // Browsers only offer this over HTTPS.
    if (navigator.clipboard) await navigator.clipboard.writeText(text);
    else copyTheOldWay(text);
  } catch {
    messages.warn(t('common.clipboard.failed'));
    return;
  }
  messages.tell(t('common.clipboard.copied'));
}

function copyTheOldWay(text: string): void {
  const field = document.createElement('textarea');
  field.value = text;
  field.className = 'spoken';
  // Outside of an open dialog, nothing can be selected.
  (document.querySelector('dialog[open]') ?? document.body).append(field);
  field.select();
  const hasCopied = document.execCommand('copy');
  field.remove();
  if (!hasCopied) throw new Error('The browser did not copy');
}

async function pictureOf(squares: boolean[][]): Promise<Blob> {
  const canvas = document.createElement('canvas');
  paint(canvas, squares, PICTURE_SIZE);
  return new Promise((resolve, reject) =>
    canvas.toBlob((picture) => (picture ? resolve(picture) : reject(new Error('Empty picture')))),
  );
}

export async function copyQrCode(squares: boolean[][]): Promise<void> {
  if (!navigator.clipboard || typeof ClipboardItem === 'undefined') {
    messages.warn(t('common.clipboard.notSupported'));
    return;
  }
  // Safari only allows this if it begins during the click.
  const item = new ClipboardItem({ 'image/png': pictureOf(squares) });
  await act(() => navigator.clipboard.write([item]), t('common.clipboard.copied'));
}

export async function saveQrCode(squares: boolean[][], name: string): Promise<void> {
  const address = URL.createObjectURL(await pictureOf(squares));
  const link = document.createElement('a');
  link.href = address;
  link.download = `${name}.png`;
  link.click();
  URL.revokeObjectURL(address);
}
