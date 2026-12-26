<script lang="ts">
  import { read } from '../../lib/api.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { Suggestion } from '../../lib/types.ts';
  import Dialog from '../../parts/Dialog.svelte';
  import Loaded from '../../parts/Loaded.svelte';

  interface Props {
    choose: (host: string) => void;
    onclose: () => void;
  }
  const { choose, onclose }: Props = $props();

  function use(host: string) {
    choose(host);
    onclose();
  }
</script>

<Dialog
  title={t('admin.config.suggest.label')}
  description={t('admin.config.suggest.description')}
  {onclose}
>
  <Loaded load={() => read<Suggestion[]>('/api/admin/ip-info')}>
    {#snippet children(suggestions)}
      <ul class="lines">
        {#each suggestions as { value, label } (value)}
          <li>
            <div>
              <strong>{value}</strong>
              <p>{label}</p>
            </div>
            <button type="button" class="button" onclick={() => use(value)}>
              {t('panel.use')}<span class="spoken"> {value}</span>
            </button>
          </li>
        {:else}
          <li>{t('common.form.noItems')}</li>
        {/each}
      </ul>
    {/snippet}
  </Loaded>
  <div class="actions">
    <button type="button" class="button" onclick={onclose}>{t('common.actions.cancel')}</button>
  </div>
</Dialog>
