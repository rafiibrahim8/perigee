import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: 'tests',
  outputDir: '/tmp/results',
  forbidOnly: true,
  fullyParallel: true,
  workers: 3,
  timeout: 30_000,
  expect: { timeout: 7_000 },
  reporter: [['list']],
  use: {
    browserName: 'chromium',
    locale: 'en-US',
    timezoneId: 'Europe/Berlin',
    // Browsers trust `localhost` even without encryption, but not this name.
    launchOptions: { args: ['--host-resolver-rules=MAP panel.test 127.0.0.1'] },
  },
});
