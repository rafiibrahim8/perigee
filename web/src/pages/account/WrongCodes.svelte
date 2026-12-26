<script lang="ts">
  import { t } from '../../lib/texts.svelte.ts';
  import Notice from '../../parts/Notice.svelte';

  interface Props {
    count: number;
  }
  const { count }: Props = $props();

  /** Fewer are probably typing errors. */
  const SUSPICIOUS = 5;
</script>

{#if count >= SUSPICIOUS}
  <div class="group">
    <Notice title={t('panel.account.wrongCodes', { count })} isUrgent>
      {t('panel.account.wrongCodesAdvice')}
    </Notice>
  </div>
{/if}
