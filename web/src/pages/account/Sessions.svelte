<script lang="ts">
  import { untrack } from 'svelte';
  import { act } from '../../lib/act.ts';
  import { ask, read } from '../../lib/api.ts';
  import { browserName } from '../../lib/browser-name.ts';
  import { timeAgo } from '../../lib/format.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { Session } from '../../lib/types.ts';
  import ActionButton from '../../parts/ActionButton.svelte';

  interface Props {
    saved: Session[];
  }
  const { saved }: Props = $props();

  let sessions = $state.raw(untrack(() => saved));

  const end = (part = '') =>
    act(async () => {
      await ask('DELETE', `/api/me/sessions${part}`);
      sessions = await read<Session[]>('/api/me/sessions');
    }, t('panel.sessions.ended'));
</script>

<section class="group">
  <h2>{t('panel.sessions.title')}</h2>
  <ul class="lines">
    {#each sessions as session (session.id)}
      {@const name = browserName(session.browser) ?? t('panel.sessions.unknownBrowser')}
      <li>
        <div>
          <strong>{name}</strong>
          <p>
            {[session.isCurrent && t('panel.sessions.current'), session.address]
              .filter(Boolean)
              .join(', ')}
          </p>
        </div>
        <div class="actions">
          <span class="dim">{timeAgo(session.lastUsedAt)}</span>
          {#if !session.isCurrent}
            <ActionButton kind="risky" action={() => end(`/${session.id}`)}>
              {t('auth.logout')}<span class="spoken"> {name}</span>
            </ActionButton>
          {/if}
        </div>
      </li>
    {/each}
  </ul>
  {#if sessions.length > 1}
    <div class="actions">
      <ActionButton action={() => end()}>{t('panel.sessions.endOthers')}</ActionButton>
    </div>
  {/if}
</section>
