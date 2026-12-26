import { readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { promisify } from 'node:util';
import { brotliCompress } from 'node:zlib';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

const COMPRESSIBLE = /\.(css|html|js|svg)$/;
const compress = promisify(brotliCompress);

/** The panel sends these to browsers, so it does not have to compress anything. */
const compressedFiles = {
  name: 'compressed-files',
  async writeBundle({ dir }) {
    const files = await readdir(dir, { recursive: true });
    const compressible = files.filter((file) => COMPRESSIBLE.test(file));
    await Promise.all(
      compressible.map(async (file) => {
        const path = join(dir, file);
        await writeFile(`${path}.br`, await compress(await readFile(path)));
      }),
    );
  },
};

/** Nothing appears before the chosen theme is known, so the page never flashes. */
const blockingScript = {
  name: 'blocking-script',
  transformIndexHtml: {
    order: 'post',
    handler: (page) =>
      page.replace('<script type="module"', '<script type="module" blocking="render"'),
  },
};

export default defineConfig({
  plugins: [svelte(), blockingScript, compressedFiles],
  // The folders of the sandbox are read-only, except for the temporary one.
  cacheDir: '/tmp/vite',
  build: {
    target: 'es2023',
    // The panel's security policy forbids addresses that contain the data.
    assetsInlineLimit: 0,
    modulePreload: { polyfill: false },
  },
});
