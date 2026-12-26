import { Refusal, Unreachable } from './api.ts';
import { Cancelled } from './confirmation.svelte.ts';
import { messages } from './messages.svelte.ts';
import { session } from './session.svelte.ts';
import { t } from './texts.svelte.ts';

export function explanationOf(error: unknown): string {
  if (error instanceof Unreachable) return t('panel.unreachable');
  if (error instanceof Refusal) return error.message;
  console.error(error);
  return t('common.notifications.unknown');
}

/** Does something for the visitor, and tells them if it did not work. */
export async function act(action: () => Promise<unknown>, success?: string): Promise<boolean> {
  messages.forgetProblems();
  try {
    await action();
  } catch (error) {
    if (!(error instanceof Cancelled) && !session.hasEnded(error))
      messages.warn(explanationOf(error));
    return false;
  }
  if (success) messages.tell(success);
  return true;
}
