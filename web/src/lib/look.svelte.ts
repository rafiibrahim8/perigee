import { saveChoice, savedChoice } from './cookies.ts';

export const DESIGNS = ['orbit', 'ledger', 'tide'] as const;
export const THEMES = ['system', 'light', 'dark'] as const;
export type Design = (typeof DESIGNS)[number];
export type Theme = (typeof THEMES)[number];

const prefersDark = matchMedia('(prefers-color-scheme: dark)');

class Look {
  design = $state<Design>(savedChoice('design', DESIGNS) ?? 'orbit');
  theme = $state<Theme>(savedChoice('theme', THEMES) ?? 'system');
  #systemIsDark = $state(prefersDark.matches);
  isDark = $derived(this.theme === 'system' ? this.#systemIsDark : this.theme === 'dark');

  constructor() {
    prefersDark.addEventListener('change', (event) => (this.#systemIsDark = event.matches));
    this.#show();
  }

  choose(choice: { design?: Design; theme?: Theme }): void {
    if (choice.design) saveChoice('design', (this.design = choice.design));
    if (choice.theme) saveChoice('theme', (this.theme = choice.theme));
  }

  #show(): void {
    $effect.root(() => {
      $effect.pre(() => {
        document.documentElement.dataset.design = this.design;
        document.documentElement.dataset.theme = this.isDark ? 'dark' : 'light';
      });
    });
  }
}

export const look = new Look();
