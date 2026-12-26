<script lang="ts">
  import { untrack } from 'svelte';
  import { ask, read } from '../../lib/api.ts';
  import { confirmed } from '../../lib/confirmation.svelte.ts';
  import { Draft } from '../../lib/draft.svelte.ts';
  import { session } from '../../lib/session.svelte.ts';
  import { t } from '../../lib/texts.svelte.ts';
  import type { User } from '../../lib/types.ts';
  import About from '../../parts/About.svelte';
  import SaveBar from '../../parts/SaveBar.svelte';
  import TextField from '../../parts/TextField.svelte';

  interface Props {
    user: User;
  }
  const { user }: Props = $props();

  async function readProfile() {
    const { name, email } = await read<User>('/api/session');
    return { name, email };
  }

  const draft = new Draft(untrack(() => ({ name: user.name, email: user.email })));

  async function save() {
    await confirmed(() => draft.save(readProfile, (profile) => ask('POST', '/api/me', profile)));
    await session.refresh();
  }
</script>

<section class="group">
  <h2>{t('panel.account.profile')}</h2>
  <div class="row">
    <TextField
      label={t('common.fields.name')}
      problem={draft.problemOf('name')}
      autocomplete="name"
      bind:value={draft.now.name}
    />
    <TextField
      label={t('common.fields.email')}
      problem={draft.problemOf('email')}
      type="email"
      autocomplete="email"
      nullable
      bind:value={draft.now.email}
    />
  </div>
</section>

<About />

<SaveBar {draft} {save} />
