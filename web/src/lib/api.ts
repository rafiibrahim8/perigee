/** Talks to the panel. Sessions are cookies that scripts cannot read. */

export type Method = 'GET' | 'POST' | 'PUT' | 'DELETE';

export interface Issue {
  field: string;
  message: string;
}

/** The panel understood the request and said no. */
export class Refusal extends Error {
  readonly status: number;
  /** Short and always in English, so code can rely on it. */
  readonly title: string;
  readonly issues: Issue[];

  constructor(status: number, title: string, message: string, issues: Issue[] = []) {
    super(message);
    this.status = status;
    this.title = title;
    this.issues = issues;
  }
}

/** The panel did not answer. */
export class Unreachable extends Error {}

interface RefusalBody {
  statusMessage?: string;
  message?: string;
  issues?: Issue[];
}

/** Whom this page belongs to. Another tab may have signed in as somebody else. */
let account: number | undefined;
export function belongTo(id: number | undefined): void {
  account = id;
}

function ownership(): Record<string, string> {
  return account === undefined ? {} : { 'panel-account': String(account) };
}

interface Request {
  body?: unknown;
  /** Nobody asked for it, so it does not keep a session alive. */
  isAutomatic?: boolean;
}

async function send(
  method: Method,
  path: string,
  { body, isAutomatic = false }: Request = {},
): Promise<Response> {
  const headers = new Headers({ accept: 'application/json', ...ownership() });
  const request: RequestInit = { method, headers };
  if (isAutomatic) headers.set('panel-automatic', '1');
  if (body !== undefined) {
    headers.set('content-type', 'application/json');
    request.body = JSON.stringify(body);
  }
  let response: Response;
  try {
    response = await fetch(path, request);
  } catch (cause) {
    throw new Unreachable('No connection to the panel', { cause });
  }
  if (response.ok) return response;
  throw await refusalIn(response);
}

async function refusalIn(response: Response): Promise<Refusal> {
  const refusal = (await response.json().catch(() => ({}))) as RefusalBody;
  const title = refusal.statusMessage ?? response.statusText;
  return new Refusal(response.status, title, refusal.message ?? title, refusal.issues);
}

export async function ask<T = unknown>(method: Method, path: string, body?: unknown): Promise<T> {
  const response = await send(method, path, { body });
  return (await response.json()) as T;
}

export async function read<T>(path: string): Promise<T> {
  return ask<T>('GET', path);
}

/** For pages that stay up to date while nobody touches them. */
export async function poll<T>(path: string): Promise<T> {
  const response = await send('GET', path, { isAutomatic: true });
  return (await response.json()) as T;
}

export async function readFile(path: string): Promise<Blob> {
  return (await send('GET', path)).blob();
}

/**
 * Whether the panel would send us to another website from here. Asking first
 * lets us explain a refusal on our own page.
 */
export async function checkDeparture(path: string): Promise<void> {
  const response = await fetch(path, { headers: ownership(), redirect: 'manual' });
  if (response.type !== 'opaqueredirect') throw await refusalIn(response);
}
