/** Choices about how this browser shows the panel. Nothing secret. */

const ONE_YEAR_IN_SECONDS = 365 * 24 * 60 * 60;

export function savedChoice<T extends string>(name: string, allowed: readonly T[]): T | undefined {
  const start = `${name}=`;
  const line = document.cookie.split('; ').find((cookie) => cookie.startsWith(start));
  const value = line?.slice(start.length);
  return allowed.find((choice) => choice === value);
}

export function saveChoice(name: string, value: string): void {
  const secure = location.protocol === 'https:' ? '; Secure' : '';
  document.cookie = `${name}=${value}; Path=/; Max-Age=${ONE_YEAR_IN_SECONDS}; SameSite=Lax${secure}`;
}
