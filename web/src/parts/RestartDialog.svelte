<script lang="ts">
  import { t } from '../lib/texts.svelte.ts';
  import { tunnel } from '../lib/tunnel.svelte.ts';
  import Question from './Question.svelte';

  interface Props {
    onclose: () => void;
  }
  const { onclose }: Props = $props();
</script>

<Question
  title={t('panel.tunnel.restart')}
  description={t('admin.interface.restartWarn')}
  answer={t('admin.interface.restart.label')}
  success={t('admin.interface.restartSuccess')}
  action={() => tunnel.restart()}
  {onclose}
/>
