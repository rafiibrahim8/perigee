import { choose, expect, panels, signIn, test } from './panel.ts';

const panel = panels.server;

test('settings are saved, and the server says when a restart is needed', async ({
  page,
  context,
}) => {
  await signIn(context, panel);
  await page.goto(`${panel}/admin/interface`);
  await page.getByLabel('Port').fill('99999');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByLabel('Port')).toHaveAttribute('aria-invalid', 'true');
  await page.getByRole('button', { name: 'Discard' }).click();
  await expect(page.getByLabel('Port')).toHaveValue('51820');
  await page.getByLabel('IPv4 range').fill('10.9.0.0/24');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByText('Saved changes wait for a restart.')).toBeVisible();
  await page.getByRole('button', { name: 'Restart VPN' }).first().click();
  await page.getByRole('dialog').getByRole('button', { name: 'Restart VPN' }).click();
  await expect(page.getByText('VPN restarted')).toBeVisible();
  await expect(page.getByText('Saved changes wait for a restart.')).toHaveCount(0);

  await page.getByRole('link', { name: 'Hooks' }).click();
  await page.getByLabel('PreUp').fill('echo "hello"');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByRole('button', { name: 'Save changes' })).toHaveCount(0);
  await page.reload();
  await expect(page.getByLabel('PreUp')).toHaveValue('echo "hello"');

  await page.getByRole('link', { name: 'Client defaults' }).click();
  await page.getByRole('button', { name: 'Suggest' }).click();
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /192\.0\.2\.80/ })
    .click();
  await expect(page.getByLabel('Address of this server')).toHaveValue('192.0.2.80');
  await page.getByRole('button', { name: 'Discard' }).click();

  await page.getByRole('link', { name: 'General' }).click();
  await page.getByRole('switch', { name: 'JSON' }).click();
  await page.getByLabel('Password').fill('metrics password');
  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByRole('button', { name: 'Save changes' })).toHaveCount(0);
  const headers = { Authorization: `Basic ${btoa('any:metrics password')}` };
  const bearer = { Authorization: 'Bearer metrics password' };
  const replies = await Promise.all(
    [headers, bearer].map((sent) => page.request.get(`${panel}/metrics/json`, { headers: sent })),
  );
  expect(replies.map((reply) => reply.status())).toContain(200);

  await page.getByRole('link', { name: 'Security log' }).click();
  await expect(page.getByText('admin changed settings').first()).toBeVisible();
  await page.getByLabel('Show').selectOption('Failed attempts');
  await expect(page.getByText('admin changed settings')).toHaveCount(0);
});

test('a form that was open for long does not undo what others changed', async ({
  page,
  context,
}) => {
  const client = `${panels.sessions}/api/client/2`;
  await signIn(context, panels.sessions);
  await page.goto(`${panels.sessions}/clients/2`);
  await page.getByLabel('Largest packet').or(page.getByLabel('MTU')).fill('1300');

  // Another administrator turns the client off and limits it meanwhile.
  const settings = await (await context.request.get(client)).json();
  const stricter = { ...settings, enabled: false, firewallIps: ['10.8.0.1/32'] };
  expect((await context.request.post(client, { data: stricter })).status()).toBe(200);

  await page.getByRole('button', { name: 'Save changes' }).click();
  await expect(page.getByRole('button', { name: 'Save changes' })).toHaveCount(0);
  await expect(page.getByRole('switch', { name: 'On' })).toHaveAttribute('aria-checked', 'false');
  const saved = await (await context.request.get(client)).json();
  expect(saved).toMatchObject({ enabled: false, firewallIps: ['10.8.0.1/32'], mtu: 1300 });
});

test('going back asks about unsaved changes, and problems in dialogs are heard', async ({
  page,
  context,
}) => {
  await choose(context, panels.sessions, { design: 'ledger' });
  await signIn(context, panels.sessions);
  await page.goto(panels.sessions);
  await page.getByRole('link', { name: 'Account' }).click();
  await page.getByLabel('Name', { exact: true }).fill('Not saved yet');
  await page.goBack();
  const leaving = page.getByRole('dialog', { name: 'Leave this page?' });
  await leaving.getByRole('button', { name: 'Stay here' }).click();
  await expect(page).toHaveURL(`${panels.sessions}/me`);
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Not saved yet');
  await page.goBack();
  await leaving.getByRole('button', { name: 'Leave without saving' }).click();
  await expect(page).toHaveURL(`${panels.sessions}/`);

  await page.route('**/api/client', (route) => route.abort());
  await page.getByRole('button', { name: 'Add client' }).click();
  const adding = page.getByRole('dialog', { name: 'Add client' });
  await adding.getByLabel('Name').fill('Unlucky');
  await adding.getByRole('button', { name: 'Add client' }).click();
  await expect(adding.getByRole('alert')).toContainText('The panel does not answer');
  await adding.getByRole('alert').getByRole('button', { name: 'Close' }).click();
  await expect(adding.getByRole('alert')).toHaveCount(0);
});
