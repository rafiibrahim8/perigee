/** Which page is shown. Addresses are those of wg-easy, so bookmarks still work. */

class Router {
  path = $state(location.pathname);
  /** Where to go once the visitor has decided about their unsaved changes. */
  waitingFor = $state<string>();
  #hasUnsavedChanges = () => false;

  constructor() {
    addEventListener('popstate', () => this.#followHistory());
    addEventListener('click', (event) => this.#follow(event));
    addEventListener('beforeunload', (event) => {
      if (this.#hasUnsavedChanges()) event.preventDefault();
    });
  }

  go(path: string): void {
    if (path === this.path) return;
    if (this.#hasUnsavedChanges()) this.waitingFor = path;
    else this.#show(path, 'pushState');
  }

  replace(path: string): void {
    this.#show(path, 'replaceState');
  }

  leaveAnyway(): void {
    const path = this.waitingFor;
    this.waitingFor = undefined;
    if (path !== undefined) this.#show(path, 'pushState');
  }

  stay(): void {
    this.waitingFor = undefined;
  }

  /** Returns what ends the watch. */
  watchUnsavedChanges(check: () => boolean): () => void {
    this.#hasUnsavedChanges = check;
    return () => {
      if (this.#hasUnsavedChanges === check) this.#hasUnsavedChanges = () => false;
    };
  }

  /** Browsers have already changed the address by then. */
  #followHistory(): void {
    const path = location.pathname;
    if (path !== this.path && this.#hasUnsavedChanges()) {
      history.pushState(null, '', this.path);
      this.waitingFor = path;
    } else {
      this.path = path;
    }
  }

  #show(path: string, how: 'pushState' | 'replaceState'): void {
    this.#hasUnsavedChanges = () => false;
    history[how](null, '', path);
    this.path = location.pathname;
    scrollTo(0, 0);
  }

  /** Links to our own pages do not load everything again. */
  #follow(event: MouseEvent): void {
    const isPlainClick =
      event.button === 0 && !event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey;
    const link = event.target instanceof Element ? event.target.closest('a') : null;
    if (
      !isPlainClick ||
      event.defaultPrevented ||
      !link ||
      link.target ||
      link.hasAttribute('download')
    )
      return;
    const isPage = link.origin === location.origin && !link.pathname.startsWith('/api/');
    if (!isPage || link.hash) return;
    event.preventDefault();
    this.go(link.pathname);
  }
}

export const router = new Router();
