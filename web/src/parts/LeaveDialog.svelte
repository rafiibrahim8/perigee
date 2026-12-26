<script lang="ts">
  import { router } from '../lib/router.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import Dialog from './Dialog.svelte';
</script>

<Dialog
  title={t('panel.leave.title')}
  description={t('panel.leave.explanation')}
  onclose={() => router.stay()}
>
  <div class="actions">
    <button type="button" class="button" onclick={() => router.leaveAnyway()}>
      {t('panel.leave.anyway')}
    </button>
    <button type="button" class="button main" onclick={() => router.stay()}>
      {t('panel.leave.stay')}
    </button>
  </div>
</Dialog>
