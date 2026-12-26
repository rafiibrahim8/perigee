<script lang="ts">
  import { tick } from 'svelte';
  import { explanationOf } from './lib/act.ts';
  import { confirmation } from './lib/confirmation.svelte.ts';
  import { messages } from './lib/messages.svelte.ts';
  import { router } from './lib/router.svelte.ts';
  import { SERVER_SECTIONS, ACCOUNT_SECTIONS } from './lib/sections.ts';
  import { session } from './lib/session.svelte.ts';
  import { t } from './lib/texts.svelte.ts';
  import Account from './pages/account/Account.svelte';
  import Client from './pages/client/Client.svelte';
  import Clients from './pages/Clients.svelte';
  import Login from './pages/door/Login.svelte';
  import Problem from './pages/door/Problem.svelte';
  import Setup from './pages/door/Setup.svelte';
  import TwoFactorLogin from './pages/door/TwoFactorLogin.svelte';
  import Server from './pages/server/Server.svelte';
  import LeaveDialog from './parts/LeaveDialog.svelte';
  import Messages from './parts/Messages.svelte';
  import PasswordDialog from './parts/PasswordDialog.svelte';

  interface Props {
    /** Why the panel refused the address that was opened. */
    refusal: string | undefined;
  }
  const { refusal }: Props = $props();

  const path = $derived(router.path.replace(/(.)\/$/, '$1'));
  const isForStrangers = $derived(path.startsWith('/login') || path.startsWith('/setup'));
  const clientId = $derived(Number(/^\/clients\/(\d+)$/.exec(path)?.[1] ?? NaN));
  const isServer = $derived(SERVER_SECTIONS.some((section) => section.path === path));
  const isAccount = $derived(ACCOUNT_SECTIONS.some((section) => section.path === path));
  let problem = $state<string>();

  $effect(() => {
    if (path === '/admin') router.replace('/admin/interface');
  });
  $effect(() => {
    if (!isForStrangers && !session.user && !refusal) void enter();
  });

  let shownPath = router.path;
  $effect(() => {
    if (router.path === shownPath) return;
    shownPath = router.path;
    confirmation.cancel();
    messages.forgetProblems();
    // Tells people who hear the page that there is a new one.
    void tick().then(() => document.getElementById('content')?.focus({ preventScroll: true }));
  });

  async function enter() {
    try {
      await session.refresh();
      problem = undefined;
    } catch (error) {
      if (!session.hasEnded(error)) problem = explanationOf(error);
    }
  }
</script>

<svelte:window
  onpointerdown={() => session.noticeVisitor()}
  onkeydown={() => session.noticeVisitor()}
/>

<a class="skip" href="#content">{t('common.skipToContent')}</a>

{#if refusal}
  <Problem explanation={refusal} />
{:else if path === '/login'}
  <Login />
{:else if path === '/login/2fa'}
  <TwoFactorLogin />
{:else if path.startsWith('/setup')}
  <Setup />
{:else if problem}
  <Problem explanation={problem} />
{:else if session.user}
  {#if path === '/'}
    <Clients />
  {:else if !Number.isNaN(clientId)}
    {#key clientId}<Client id={clientId} />{/key}
  {:else if isServer && session.isAdministrator}
    <Server />
  {:else if isAccount}
    <Account />
  {:else}
    <Problem explanation={t('panel.problem.unknownPage')} />
  {/if}
{/if}

{#if confirmation.isAsking}<PasswordDialog />{/if}
{#if router.waitingFor}<LeaveDialog />{/if}
<Messages />

<style>
  .skip {
    position: fixed;
    top: 8px;
    left: 8px;
    z-index: 9;
    padding: 12px 18px;
    border-radius: var(--button-corner);
    background: var(--text);
    color: var(--bg);
  }
  .skip:not(:focus) {
    clip-path: inset(50%);
  }
</style>
