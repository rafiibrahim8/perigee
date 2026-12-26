import { Refusal, ask } from './api.ts';

const NEEDS_PASSWORD = 'Confirm your password first';

/** Lets the visitor prove who they are when a change needs it. */
class Confirmation {
  isAsking = $state(false);
  #answer: ((isConfirmed: boolean) => void) | undefined;

  async confirm(currentPassword: string): Promise<void> {
    const answer = this.#answer;
    await ask('POST', '/api/me/confirm', { currentPassword });
    // Meanwhile, the visitor may have cancelled this and begun something else.
    if (answer === this.#answer) this.#finish(true);
  }

  cancel(): void {
    this.#finish(false);
  }

  request(): Promise<boolean> {
    this.cancel();
    this.isAsking = true;
    return new Promise((resolve) => (this.#answer = resolve));
  }

  #finish(isConfirmed: boolean): void {
    this.isAsking = false;
    this.#answer?.(isConfirmed);
    this.#answer = undefined;
  }
}

export const confirmation = new Confirmation();

/** Nothing happened, and the visitor can already see why. */
export class Cancelled extends Error {}

/** Repeats a change that was refused for lack of a recent password check. */
export async function confirmed<T>(change: () => Promise<T>): Promise<T> {
  try {
    return await change();
  } catch (error) {
    if (!(error instanceof Refusal) || error.title !== NEEDS_PASSWORD) throw error;
    if (!(await confirmation.request())) throw new Cancelled();
    return change();
  }
}
