<script lang="ts">
  import { t } from '../../lib/texts.svelte.ts';
  import Door from './Door.svelte';

  /** For addresses that led nowhere. */
  interface Props {
    explanation: string;
  }
  const { explanation }: Props = $props();
</script>

<Door title={t('panel.problem.title')}>
  <p>{explanation}</p>
  <div class="stack">
    <!-- Loads everything again, because this may have been another website's doing. -->
    <a class="button main" href="/login?auto_launch=false" target="_self">
      {t('panel.problem.home')}
    </a>
  </div>
</Door>
