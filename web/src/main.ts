import './styles/fonts.css';
import './styles/themes.css';
import './styles/base.css';
import { mount } from 'svelte';
import App from './App.svelte';
import './lib/look.svelte.ts';
import { session } from './lib/session.svelte.ts';
import { texts } from './lib/texts.svelte.ts';

const target = document.getElementById('app');
if (!target) throw new Error('The page has no place for the panel');
const refusal = document.querySelector<HTMLMetaElement>('meta[name=refusal]')?.content;

// Pages do without this if the panel cannot be reached, and say so themselves.
const learning = session.learnAboutPanel().catch(() => undefined);
await Promise.all([texts.load(), learning]);
mount(App, { target, props: { refusal } });
