import english from '../texts/en.json';
import { saveChoice, savedChoice } from './cookies.ts';

export type TextKey = keyof typeof english;
type Texts = Partial<Record<TextKey, string>>;

const COOKIE = 'i18n_redirected';
const FALLBACK = 'en';
const FILES = import.meta.glob<Texts>('../texts/*.json', { import: 'default' });

const nameOfFile = (path: string) => path.slice(path.lastIndexOf('/') + 1, -'.json'.length);

export const LANGUAGES: readonly string[] = Object.keys(FILES).map(nameOfFile);

export function nameOfLanguage(code: string): string {
  return new Intl.DisplayNames([code], { type: 'language' }).of(code) ?? code;
}

/** Finds `de` for `de-AT`, and `pt-BR` for `pt`. */
export function closestLanguage(wanted: readonly string[], known: readonly string[]): string {
  const primary = (tag: string) => tag.split('-')[0]?.toLowerCase();
  for (const tag of wanted) {
    const exact = known.find((code) => code.toLowerCase() === tag.toLowerCase());
    const related = known.find((code) => primary(code) === primary(tag));
    if (exact ?? related) return exact ?? related ?? FALLBACK;
  }
  return FALLBACK;
}

class Translations {
  language = $state(FALLBACK);
  #chosen = $state.raw<Texts>(english);

  async load(): Promise<void> {
    const saved = savedChoice(COOKIE, LANGUAGES);
    await this.#use(saved ?? closestLanguage(navigator.languages, LANGUAGES));
  }

  async choose(language: string): Promise<void> {
    saveChoice(COOKIE, language);
    await this.#use(language);
  }

  /** Whatever is not translated yet appears in English. */
  text(key: TextKey, values: Record<string, string | number> = {}): string {
    const text = this.#chosen[key] ?? english[key];
    return text.replace(/\{(\w+)\}/g, (whole, name: string) => String(values[name] ?? whole));
  }

  async #use(language: string): Promise<void> {
    // A missing file must not keep anyone from using the panel.
    const chosen = await FILES[`../texts/${language}.json`]?.().catch(() => undefined);
    this.#chosen = chosen ?? english;
    this.language = chosen ? language : FALLBACK;
    document.documentElement.lang = this.language;
  }
}

export const texts = new Translations();

export const t = (key: TextKey, values?: Record<string, string | number>): string =>
  texts.text(key, values);
