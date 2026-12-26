import { untrack } from 'svelte';

/** Nobody can use or hear anything outside of the topmost dialog. */
class Dialogs {
  #open = $state.raw<readonly string[]>([]);
  top = $derived(this.#open.at(-1));

  /** Returns what ends it. */
  open(id: string): () => void {
    const others = untrack(() => this.#open);
    this.#open = [...others, id];
    return () => (this.#open = this.#open.filter((other) => other !== id));
  }
}

export const dialogs = new Dialogs();
