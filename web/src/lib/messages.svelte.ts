/** Good news disappears by itself. Problems stay until the next try. */

import { untrack } from 'svelte';

const SHOWN_FOR = 6_000;

export interface Message {
  id: number;
  text: string;
  isProblem: boolean;
}

class Messages {
  shown = $state<Message[]>([]);
  #count = 0;

  tell(text: string): void {
    this.#add(text, false);
  }

  warn(text: string): void {
    this.#add(text, true);
  }

  dismiss(id: number): void {
    this.shown = this.shown.filter((message) => message.id !== id);
  }

  forgetProblems(): void {
    // Whoever begins something new does not depend on what was shown before.
    const shown = untrack(() => this.shown);
    this.shown = shown.filter((message) => !message.isProblem);
  }

  #add(text: string, isProblem: boolean): void {
    const id = ++this.#count;
    this.shown = [
      ...this.shown.filter((message) => message.text !== text),
      { id, text, isProblem },
    ];
    if (!isProblem) setTimeout(() => this.dismiss(id), SHOWN_FOR);
  }
}

export const messages = new Messages();
