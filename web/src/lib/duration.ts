export const UNITS = { minutes: 60, hours: 60 * 60, days: 24 * 60 * 60 } as const;
export type Unit = keyof typeof UNITS;

/** The largest unit that needs no fraction. */
export function unitOf(seconds: number): Unit {
  const units: Unit[] = ['days', 'hours'];
  return units.find((unit) => seconds > 0 && seconds % UNITS[unit] === 0) ?? 'minutes';
}

/** Never less than what was typed, so a fraction of a second does not end a session. */
export const secondsOf = (count: number, unit: Unit): number => Math.ceil(count * UNITS[unit]);
