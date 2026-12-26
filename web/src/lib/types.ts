/** What the panel sends. The names are those of wg-easy's API. */

export const ADMINISTRATOR = 1;

export interface User {
  id: number;
  role: number;
  username: string;
  name: string;
  email: string | null;
  totpVerified: boolean;
  oauthProvider: string | null;
  hasPassword: boolean;
}

export interface Information {
  currentRelease: string;
  latestRelease: { version: string; changelog: string };
  updateAvailable: boolean;
  insecure: boolean;
  isAwg: boolean;
  firewallEnabled: boolean;
}

export interface LoginMethods {
  oauthEnabled: boolean;
  passwordDisabled: boolean;
  autoLaunchProvider: string | null;
  providers?: Record<string, { enabled: boolean; friendlyName: string }>;
}

export interface Connection {
  latestHandshakeAt: string | null;
  endpoint: string | null;
  transferRx: number | null;
  transferTx: number | null;
}

export interface ClientOutline extends Connection {
  id: number;
  name: string;
  enabled: boolean;
  ipv4Address: string;
  ipv6Address: string;
  hasPrivateKey: boolean;
  expiresAt: string | null;
  createdAt: string;
}

export interface Hooks {
  preUp: string;
  postUp: string;
  preDown: string;
  postDown: string;
}

export interface PeerObfuscation {
  jC: number | null;
  jMin: number | null;
  jMax: number | null;
  i1: string | null;
  i2: string | null;
  i3: string | null;
  i4: string | null;
  i5: string | null;
  contentPaddingAddition: string | null;
  rekeyAfterTime: string | null;
  rekeyTimeout: string | null;
  rejectAfterTime: string | null;
  keepaliveTimeout: string | null;
  maxHandshakeAttempts: string | null;
  disableCookies: boolean | null;
}

export interface SharedObfuscation {
  s1: number | null;
  s2: number | null;
  s3: number | null;
  s4: number | null;
  h1: string | null;
  h2: string | null;
  h3: string | null;
  h4: string | null;
  headerProtectionKey: string | null;
  randomTrailers: boolean | null;
}

export interface ClientSettings extends Hooks, PeerObfuscation {
  name: string;
  enabled: boolean;
  expiresAt: string | null;
  ipv4Address: string;
  ipv6Address: string;
  allowedIps: string[] | null;
  serverAllowedIps: string[];
  firewallIps: string[] | null;
  mtu: number | null;
  persistentKeepalive: number;
  serverEndpoint: string | null;
  dns: string[] | null;
}

interface SavedClient extends ClientSettings {
  id: number;
  userId: number;
  publicKey: string;
  hasPrivateKey: boolean;
  createdAt: string;
}

export interface OneTimeLink {
  oneTimeLink: string;
  expiresAt: string;
}

export interface ClientDetails extends SavedClient {
  hasPreSharedKey: boolean;
  endpoint: string | null;
}

export interface GeneralSettings {
  sessionTimeout: number;
  metricsPrometheus: boolean;
  metricsJson: boolean;
  metricsPassword: string | null;
}

export interface InterfaceSettings extends SharedObfuscation, PeerObfuscation {
  device: string;
  port: number;
  mtu: number | null;
  routingTable: string;
  enabled: boolean;
  firewallEnabled: boolean;
}

export interface ServerInterface extends InterfaceSettings {
  name: string;
  publicKey: string;
  ipv4Cidr: string;
  ipv6Cidr: string;
  restartRequired: boolean;
}

export interface ServerHooks extends Hooks {
  locked: boolean;
}

export interface ClientDefaults {
  host: string;
  port: number;
  defaultMtu: number | null;
  defaultPersistentKeepalive: number;
  defaultGeneratePreSharedKey: boolean;
  defaultDns: string[];
  defaultAllowedIps: string[];
  defaultJC: number | null;
  defaultJMin: number | null;
  defaultJMax: number | null;
  defaultI1: string | null;
  defaultI2: string | null;
  defaultI3: string | null;
  defaultI4: string | null;
  defaultI5: string | null;
}

export interface TunnelState {
  name: string;
  isRunning: boolean;
  /** Whether every change has reached the tunnel. Like the rest, only for administrators. */
  isComplete?: boolean;
  /** What an administrator can do about the last change that failed. */
  advice?: string | null;
  restartRequired?: boolean;
  /** Clients whose host name nobody could find. */
  unknownHosts?: number[];
}

export interface Session {
  id: number;
  isCurrent: boolean;
  createdAt: string;
  lastUsedAt: string;
  expiresAt: string | null;
  address: string | null;
  browser: string | null;
}

export interface SecurityEvent {
  happenedAt: string;
  type: string;
  isFailure: boolean;
  times: number;
  detail: string | null;
  username: string | null;
  address: string | null;
}

export interface Suggestion {
  value: string;
  label: string;
}
