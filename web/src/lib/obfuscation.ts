import type { ClientDefaults, PeerObfuscation, SharedObfuscation } from './types.ts';

/** The settings of AmneziaWG, by how they are written. */
type KeysOf<T, Value> = {
  [Key in keyof T]-?: Exclude<T[Key], null> extends Value ? Key : never;
}[keyof T];

export const JUNK = ['jC', 'jMin', 'jMax'] as const satisfies KeysOf<PeerObfuscation, number>[];
export const PACKETS = ['i1', 'i2', 'i3', 'i4', 'i5'] as const satisfies KeysOf<
  PeerObfuscation,
  string
>[];
export const RANGES = [
  'contentPaddingAddition',
  'rekeyAfterTime',
  'rekeyTimeout',
  'rejectAfterTime',
  'keepaliveTimeout',
  'maxHandshakeAttempts',
] as const satisfies KeysOf<PeerObfuscation, string>[];
export const PADDINGS = ['s1', 's2', 's3', 's4'] as const satisfies KeysOf<
  SharedObfuscation,
  number
>[];
export const HEADERS = ['h1', 'h2', 'h3', 'h4'] as const satisfies KeysOf<
  SharedObfuscation,
  string
>[];

export const DEFAULT_JUNK = {
  jC: 'defaultJC',
  jMin: 'defaultJMin',
  jMax: 'defaultJMax',
} as const satisfies Record<(typeof JUNK)[number], KeysOf<ClientDefaults, number>>;
export const DEFAULT_PACKETS = {
  i1: 'defaultI1',
  i2: 'defaultI2',
  i3: 'defaultI3',
  i4: 'defaultI4',
  i5: 'defaultI5',
} as const satisfies Record<(typeof PACKETS)[number], KeysOf<ClientDefaults, string>>;
