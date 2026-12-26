<script lang="ts">
  import { dayAndTime } from '../../lib/format.ts';
  import { EVENT_FILTERS, type EventFilter, fits, textFor } from '../../lib/security-events.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { SecurityEvent } from '../../lib/types.ts';
  import Field from '../../parts/Field.svelte';

  interface Props {
    events: SecurityEvent[];
  }
  const { events }: Props = $props();

  const MORE_AT_ONCE = 50;
  let filter = $state<EventFilter>('all');
  let limit = $state(MORE_AT_ONCE);
  const fitting = $derived(events.filter((event) => fits(event, filter)));

  function describe(event: SecurityEvent): string {
    const text = textFor(event);
    const name = event.username ?? t('panel.log.someone');
    return text ? t(text, { name }) : event.type;
  }
  const details = (event: SecurityEvent) =>
    [event.detail, event.address, event.times > 1 && t('panel.log.times', { count: event.times })]
      .filter(Boolean)
      .join(', ');
</script>

<section class="group">
  <h2>{t('panel.log.title')}</h2>
  <p>{t('panel.log.explanation')}</p>
  <div class="filter">
    <Field label={t('panel.log.show')}>
      {#snippet input(wiring)}
        <select {...wiring} bind:value={filter}>
          {#each EVENT_FILTERS as name (name)}
            <option value={name}>{t(`panel.log.filters.${name}`)}</option>
          {/each}
        </select>
      {/snippet}
    </Field>
  </div>
  <ul class="lines">
    {#each fitting.slice(0, limit) as event, index (index)}
      <li>
        <div>
          <strong>{describe(event)}</strong>
          <p>{details(event)}</p>
        </div>
        <time class="dim" datetime={event.happenedAt}>{dayAndTime(event.happenedAt)}</time>
      </li>
    {:else}
      <li class="dim">{t('common.form.noItems')}</li>
    {/each}
  </ul>
  {#if fitting.length > limit}
    <div class="actions">
      <button type="button" class="button" onclick={() => (limit += MORE_AT_ONCE)}>
        {t('panel.log.more')}
      </button>
    </div>
  {/if}
</section>

<style>
  .filter {
    max-width: 260px;
  }
</style>
