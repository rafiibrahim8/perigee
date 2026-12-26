<script lang="ts">
  import { untrack } from 'svelte';
  import { ask, read } from '../../lib/api.ts';
  import { confirmed } from '../../lib/confirmation.svelte.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import { tunnel } from '../../lib/tunnel.svelte.ts';
  import type { ServerHooks } from '../../lib/types.ts';
  import HookFields from '../../parts/HookFields.svelte';
  import Notice from '../../parts/Notice.svelte';
  import SaveBar from '../../parts/SaveBar.svelte';

  const HOOKS = '/api/admin/hooks';

  interface Props {
    saved: ServerHooks;
  }
  const { saved }: Props = $props();

  const draft = new Draft(untrack(() => saved));

  async function save() {
    await confirmed(() =>
      draft.save(
        () => read<ServerHooks>(HOOKS),
        (hooks) => ask('POST', HOOKS, hooks),
      ),
    );
    await tunnel.refresh();
  }
</script>

<section class="group">
  <h2>{t('panel.server.hooks')}</h2>
  <p>{t('panel.server.hooksHint')}</p>
  {#if saved.locked}<Notice>{t('panel.server.hooksLocked')}</Notice>{/if}
  <HookFields {draft} rows={4} disabled={saved.locked} />
</section>

<SaveBar {draft} {save} />
