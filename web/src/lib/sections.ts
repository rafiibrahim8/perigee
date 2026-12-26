import type { TextKey } from './texts.svelte.ts';

export interface Section {
  path: string;
  name: TextKey;
}

export const SERVER_SECTIONS = [
  { path: '/admin/interface', name: 'admin.interface.title' },
  { path: '/admin/config', name: 'panel.server.defaults' },
  { path: '/admin/hooks', name: 'admin.hooks.title' },
  { path: '/admin/general', name: 'admin.general.title' },
  { path: '/admin/log', name: 'panel.log.title' },
] as const satisfies Section[];

export const ACCOUNT_SECTIONS = [
  { path: '/me', name: 'panel.account.profile' },
  { path: '/me/sign-in', name: 'panel.account.signIn' },
  { path: '/me/sessions', name: 'panel.account.sessions' },
  { path: '/me/appearance', name: 'panel.account.appearance' },
] as const satisfies Section[];

export interface Area extends Section {
  sections: readonly Section[];
  isForAdministrators: boolean;
}

const AREAS: readonly Area[] = [
  { path: '/', name: 'clients.title', sections: [], isForAdministrators: false },
  {
    path: '/admin/interface',
    name: 'panel.server.title',
    sections: SERVER_SECTIONS,
    isForAdministrators: true,
  },
  { path: '/me', name: 'account.title', sections: ACCOUNT_SECTIONS, isForAdministrators: false },
];

export const areasFor = (isAdministrator: boolean): readonly Area[] =>
  AREAS.filter((area) => isAdministrator || !area.isForAdministrators);

export function isInArea(area: Area, path: string): boolean {
  if (area.path === '/') return path === '/' || path.startsWith('/clients/');
  return area.sections.some((section) => section.path === path);
}
