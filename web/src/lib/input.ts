/** Between what people type and what the panel saves. */

/**
 * Text that is not a number stays as it is, because the panel explains best what
 * is wrong with it.
 */
export function numberFrom(text: string): number | null {
  const trimmed = text.trim();
  if (trimmed === '') return null;
  return /^(0|[1-9]\d*)$/.test(trimmed) ? Number(trimmed) : (text as unknown as number);
}

export function listFrom(text: string): string[] {
  return text
    .split(/[,\n]/)
    .map((entry) => entry.trim())
    .filter((entry) => entry !== '');
}

export const textFrom = (list: readonly string[] | null): string => (list ?? []).join(', ');

export function areEqual(first: unknown, second: unknown): boolean {
  return JSON.stringify(first) === JSON.stringify(second);
}
