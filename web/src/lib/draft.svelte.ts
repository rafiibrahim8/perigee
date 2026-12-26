import { type Issue, Refusal } from './api.ts';
import { Cancelled } from './confirmation.svelte.ts';
import { areEqual } from './input.ts';

/** Settings that someone edits, next to what is saved. */
export class Draft<T extends object> {
  #saved = $state.raw() as T;
  now = $state() as T;
  issues = $state.raw<Issue[]>([]);
  isChanged = $derived(!areEqual(this.now, this.#saved));

  constructor(saved: T) {
    this.start(saved);
  }

  start(saved: T): void {
    this.#saved = structuredClone(saved);
    this.now = structuredClone(saved);
    this.issues = [];
  }

  discard(): void {
    this.start(this.#saved);
  }

  hasChanged(...fields: (keyof T)[]): boolean {
    return fields.some((field) => !areEqual(this.now[field], this.#saved[field]));
  }

  /**
   * Someone else may have saved since this page was opened, so only what was
   * changed here replaces the newest settings. Whoever keeps typing meanwhile
   * does not lose anything.
   */
  async save(
    read: () => Promise<T>,
    send: (settings: T) => Promise<unknown>,
    fields = Object.keys(this.now) as (keyof T)[],
  ): Promise<void> {
    const sent = $state.snapshot(this.now) as T;
    const changed = fields.filter((field) => this.hasChanged(field));
    await send({ ...(await read()), ...only(changed, sent) });
    const saved = await read();
    const untouched = fields.filter((field) => areEqual(this.now[field], sent[field]));
    this.#saved = { ...this.#saved, ...only(fields, saved) };
    Object.assign(this.now, structuredClone(only(untouched, saved)));
  }

  /** Entries of a list are reported as `dns.0`. */
  problemOf(field: keyof T & string): string | undefined {
    const issue = this.issues.find(({ field: name }) => name.split('.')[0] === field);
    return issue?.message;
  }

  /** Shows problems at their fields if it can, and otherwise passes them on. */
  async submit(change: () => Promise<unknown>): Promise<void> {
    this.issues = [];
    try {
      await change();
    } catch (error) {
      const issues = error instanceof Refusal ? error.issues : [];
      const areAllKnown = issues.every(({ field }) => (field.split('.')[0] ?? '') in this.now);
      if (issues.length === 0 || !areAllKnown) throw error;
      this.issues = issues;
      requestAnimationFrame(goToFirstProblem);
      throw new Cancelled();
    }
  }
}

const only = <T extends object>(fields: (keyof T)[], settings: T): Partial<T> =>
  Object.fromEntries(fields.map((field) => [field, settings[field]])) as Partial<T>;

function goToFirstProblem(): void {
  const page = document.querySelector('dialog[open]') ?? document;
  page.querySelector<HTMLElement>('[aria-invalid=true]')?.focus();
}
