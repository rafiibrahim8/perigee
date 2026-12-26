<script lang="ts">
  import { clientList } from '../../lib/client-list.svelte.ts';
  import { type BulkAction, changeClients } from '../../lib/clients.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import Question from '../Question.svelte';

  const list = clientList;
  const count = $derived(list.chosen.length);
  const actions = $derived<BulkAction[]>(
    session.isAdministrator ? ['enable', 'disable', 'delete'] : ['delete'],
  );
  /** Exactly those who were chosen when the question appeared. */
  interface Plan {
    action: BulkAction;
    ids: readonly number[];
  }
  let plan = $state.raw<Plan>();

  const ask = (action: BulkAction) =>
    (plan = { action, ids: list.chosen.map((client) => client.id) });

  async function carryOut({ action, ids }: Plan) {
    await changeClients(action, ids);
    list.chooseNobody();
  }
</script>

{#if count > 0}
  <div class="bulk" role="region" aria-label={t('clients.bulk.title')}>
    <span role="status">{t('clients.bulk.selected', { count })}</span>
    {#each actions as action (action)}
      <button type="button" class:destructive={action === 'delete'} onclick={() => ask(action)}>
        {t(`clients.bulk.actions.${action}.label`)}
      </button>
    {/each}
    <button type="button" onclick={() => list.chooseNobody()}>
      {t('clients.bulk.clearSelection')}
    </button>
  </div>
{/if}

{#if plan}
  {@const { action, ids } = plan}
  {@const count = ids.length}
  <Question
    title={t(`clients.bulk.actions.${action}.title`, { count })}
    description={t(`clients.bulk.actions.${action}.description`)}
    answer={t(`clients.bulk.actions.${action}.label`)}
    success={t(`clients.bulk.actions.${action}.success`, { count })}
    isDestructive={action === 'delete'}
    action={async () => plan && carryOut(plan)}
    onclose={() => (plan = undefined)}
  />
{/if}

<style>
  .bulk {
    position: sticky;
    bottom: 22px;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    width: fit-content;
    max-width: calc(100% - 24px);
    margin: 0 auto 22px;
    padding: 8px 8px 8px 18px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: #0e2230;
    color: #fff;
    box-shadow: 0 10px 30px #0e223055;
  }
  span {
    margin-right: 12px;
  }
  button {
    padding: 9px 14px;
    border: 0;
    border-radius: 6px;
    background: #24394a;
    color: #fff;
  }
  button:hover {
    background: #345066;
  }
  button:focus-visible {
    outline-color: #fff;
  }
  .destructive,
  .destructive:hover {
    background: #c4321c;
  }
</style>
