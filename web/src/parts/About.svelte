<script lang="ts">
  import { session } from '../lib/session.svelte.ts';
  import { t } from '../lib/texts.svelte.ts';
  import Notice from './Notice.svelte';

  const ORIGINAL = 'https://github.com/wg-easy/wg-easy';
  const RELEASES = 'https://github.com/rafiibrahim8/perigee/releases/tag/';
  const LINKS = [
    { name: 'common.documentation', address: 'https://wg-easy.github.io/wg-easy/latest/' },
    { name: 'panel.about.license', address: `${ORIGINAL}/blob/master/LICENSE` },
    { name: 'common.donate', address: `${ORIGINAL}#donate` },
  ] as const;

  const information = $derived(session.information);
  // Since the page was opened, the panel may have heard of a new version.
  session.learnAboutPanel().catch(() => undefined);
</script>

<section class="group">
  <h2>{t('panel.about.title')}</h2>
  {#if session.isAdministrator && information?.updateAvailable}
    {@const { version, changelog } = information.latestRelease}
    <Notice title={t('common.update.available')}>
      {changelog}
      {#snippet action()}
        <a
          class="button"
          href="{RELEASES}{encodeURIComponent(version)}"
          target="_blank"
          rel="noopener noreferrer"
        >
          {t('panel.about.version', { version })}
        </a>
      {/snippet}
    </Notice>
  {/if}
  <ul class="lines">
    <li>
      <div>
        <strong>{t('panel.about.version', { version: information?.currentRelease ?? '' })}</strong>
        <p>
          {t('panel.about.basedOn')}
          <a href={ORIGINAL} target="_blank" rel="noopener noreferrer">wg-easy</a>
        </p>
      </div>
      <div class="actions">
        {#each LINKS as { name, address } (name)}
          <a class="button" href={address} target="_blank" rel="noopener noreferrer">{t(name)}</a>
        {/each}
      </div>
    </li>
  </ul>
</section>
