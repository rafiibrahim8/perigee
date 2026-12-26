import { Refusal, ask, belongTo, read } from './api.ts';
import { confirmation } from './confirmation.svelte.ts';
import { router } from './router.svelte.ts';
import { ADMINISTRATOR, type Information, type User } from './types.ts';

const LOGIN = '/login';
const ANOTHER_ACCOUNT = 'Another account signed in';
const TIME_BETWEEN_SIGNS = 5 * 60 * 1000;

class Session {
  user = $state.raw<User>();
  information = $state.raw<Information>();
  /** Whoever just signed out does not want to be signed in again at once. */
  hasLeft = false;
  isAdministrator = $derived(this.user?.role === ADMINISTRATOR);

  /** Everyone may know these, even before signing in. */
  async learnAboutPanel(): Promise<Information> {
    this.information = await read<Information>('/api/information');
    return this.information;
  }

  #lastSign = performance.now();

  async refresh(): Promise<void> {
    this.user = await read<User>('/api/session');
    belongTo(this.user.id);
  }

  /** Someone is here, even if what they do needs no request. */
  noticeVisitor(): void {
    const isRecent = performance.now() - this.#lastSign < TIME_BETWEEN_SIGNS;
    if (!this.user || isRecent) return;
    this.#lastSign = performance.now();
    this.refresh().catch((error: unknown) => this.hasEnded(error));
  }

  async signOut(): Promise<void> {
    await ask('DELETE', '/api/session');
    this.hasLeft = true;
    this.forget();
  }

  forget(): void {
    this.user = undefined;
    belongTo(undefined);
    confirmation.cancel();
    router.replace(LOGIN);
  }

  /** Whether the visitor has to sign in again, which this also starts. */
  hasEnded(error: unknown): boolean {
    if (!isEndOfSession(error)) return false;
    // Starts again with whoever that is.
    if (error.title === ANOTHER_ACCOUNT) location.replace('/');
    else this.forget();
    return true;
  }
}

export const isEndOfSession = (error: unknown): error is Refusal =>
  error instanceof Refusal && error.status === 401;

export const session = new Session();
