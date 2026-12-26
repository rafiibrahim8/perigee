import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';

const HERE = import.meta.dirname;
const TEXTS = join(HERE, 'texts');

const read = (language: string) =>
  JSON.parse(readFileSync(join(TEXTS, language), 'utf8')) as Record<string, string>;
const placeholdersOf = (text: string) => new Set(text.match(/\{\w+\}/g));

const english = read('en.json');
const languages = readdirSync(TEXTS);
const code = readdirSync(HERE, { recursive: true, encoding: 'utf8' })
  .filter((name) => /(?<!\.test)\.(svelte|ts)$/.test(name))
  .map((name) => readFileSync(join(HERE, name), 'utf8'))
  .join('\n');

test('every text is used', () => {
  const templates = [...code.matchAll(/`([a-z][\w.]*\.\$\{[^`]*)`/g)].map(
    ([, template = '']) =>
      new RegExp(`^${template.replaceAll('.', '\\.').replaceAll(/\$\{[^}]*\}/g, '\\w+')}$`),
  );
  const unused = Object.keys(english).filter(
    (key) => !code.includes(`'${key}'`) && !templates.some((template) => template.test(key)),
  );
  assert.deepEqual(unused, []);
});

test('translations have the same texts and placeholders', () => {
  for (const language of languages) {
    const translation = read(language);
    assert.deepEqual(Object.keys(translation), Object.keys(english), language);
    for (const [key, text] of Object.entries(translation)) {
      assert.notEqual(text, '', `${language}: ${key}`);
      const [expected, found] = [english[key] ?? '', text].map(placeholdersOf);
      assert.deepEqual(found, expected, `${language}: ${key}`);
    }
  }
});
