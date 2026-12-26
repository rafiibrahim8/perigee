import { texts } from './texts.svelte.ts';

const UNITS = ['byte', 'kilobyte', 'megabyte', 'gigabyte', 'terabyte', 'petabyte'] as const;
const STEP = 1000;
const LAPSES = [
  ['day', 24 * 60 * 60],
  ['hour', 60 * 60],
  ['minute', 60],
  ['second', 1],
] as const;

function inUnits(bytes: number, suffix: '' | '-per-second'): string {
  const power = bytes < 1 ? 0 : Math.floor(Math.log(bytes) / Math.log(STEP));
  const index = Math.min(power, UNITS.length - 1);
  const value = bytes / STEP ** index;
  const text = new Intl.NumberFormat(texts.language, {
    style: 'unit',
    unit: `${UNITS[index] ?? 'byte'}${suffix}`,
    unitDisplay: index === 0 ? 'narrow' : 'short',
    // Whole kilobytes are exact enough, and quieter to look at.
    maximumFractionDigits: index < 2 ? 0 : 1,
    minimumFractionDigits: index < 2 ? 0 : 1,
  }).format(value);
  // The short name of a byte is a whole word, and the narrow one has no space.
  return text.replace(/(\d)(\p{L})/u, '$1\u00a0$2');
}

export const size = (bytes: number): string => inUnits(bytes, '');
export const speed = (bytesPerSecond: number): string => inUnits(bytesPerSecond, '-per-second');

export function timeAgo(moment: string, now = Date.now()): string {
  const seconds = Math.max(0, Math.round((now - Date.parse(moment)) / 1000));
  const [unit, length] = LAPSES.find(([, length]) => seconds >= length) ?? ['second', 1];
  const format = new Intl.RelativeTimeFormat(texts.language, {
    numeric: seconds === 0 ? 'auto' : 'always',
  });
  return format.format(-Math.floor(seconds / length), unit);
}

export function day(moment: string): string {
  return new Intl.DateTimeFormat(texts.language, { dateStyle: 'medium' }).format(new Date(moment));
}

export function dayAndTime(moment: string): string {
  const format = new Intl.DateTimeFormat(texts.language, {
    dateStyle: 'medium',
    timeStyle: 'short',
  });
  return format.format(new Date(moment));
}

/** For `datetime-local` fields, which know no time zone. */
export function toLocalInput(moment: string): string {
  const date = new Date(moment);
  if (Number.isNaN(date.getTime())) return '';
  const shifted = new Date(date.getTime() - date.getTimezoneOffset() * 60_000);
  return shifted.toISOString().slice(0, 16);
}

export function fromLocalInput(text: string): string | null {
  return text === '' ? null : new Date(text).toISOString();
}
