import type { TextKey } from './texts.svelte.ts';
import type { SecurityEvent } from './types.ts';

export const EVENT_FILTERS = ['all', 'failures', 'settings'] as const;
export type EventFilter = (typeof EVENT_FILTERS)[number];

const SETTINGS_CHANGED = 'settings-changed';

const TEXTS: Record<string, TextKey> = {
  password: 'panel.log.wrongPassword',
  basic: 'panel.log.wrongPassword',
  '2fa': 'panel.log.wrongCode',
  'one-time-link': 'panel.log.wrongLink',
  metrics: 'panel.log.wrongMetricsPassword',
  login: 'panel.log.login',
  'password-changed': 'panel.log.passwordChanged',
  'email-changed': 'panel.log.emailChanged',
  '2fa-enabled': 'panel.log.twoFactorEnabled',
  '2fa-disabled': 'panel.log.twoFactorDisabled',
  'oauth-linked': 'panel.log.accountLinked',
  'oauth-unlinked': 'panel.log.accountUnlinked',
  'administrator-created': 'panel.log.administratorCreated',
  [SETTINGS_CHANGED]: 'panel.log.settingsChanged',
};

/** Absent for kinds that a newer version of the panel wrote down. */
export const textFor = (event: SecurityEvent): TextKey | undefined => TEXTS[event.type];

export function fits(event: SecurityEvent, filter: EventFilter): boolean {
  if (filter === 'failures') return event.isFailure;
  return filter === 'all' || event.type === SETTINGS_CHANGED;
}
