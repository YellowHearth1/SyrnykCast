// «Журнал дій»: every action the server writes down has words for people. The server's own source
// is read, so an action added tomorrow without words fails here and not in front of the owner.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const source = readFileSync(join(root, 'web/assets/admin-journal.js'), 'utf8');
const titles = new Set([...source.slice(source.indexOf('export const TITLES'), source.indexOf('const ACTORS')).matchAll(/(?:^|[,{]\s*|\n\s*)'?([a-z0-9_.]+)'?: '/g)].map((found) => found[1]));

/** The arguments of each `.audit(…)` call, and the names a variable passed there may hold. */
function actionsIn(rust) {
  const found = new Set();
  for (const call of rust.matchAll(/\.audit\(\s*([\s\S]*?)\)\s*\.await/g)) {
    const [, second = ''] = call[1].split(/,\s*/);
    if (second.startsWith('"')) found.add(second.slice(1, -1));
    else if (/^if /.test(second)) for (const name of second.matchAll(/"([a-z0-9_.]+)"/g)) found.add(name[1]);
    else if (second === 'action') for (const choice of rust.matchAll(/let action = if [^;]*;/g)) for (const name of choice[0].matchAll(/\{\s*"([a-z0-9_.]+)"\s*\}/g)) found.add(name[1]);
  }
  return found;
}

const files = (folder) => readdirSync(folder, { withFileTypes: true }).flatMap((entry) => (entry.isDirectory() ? files(join(folder, entry.name)) : entry.name.endsWith('.rs') ? [join(folder, entry.name)] : []));

globalThis.document = { querySelector: () => null, documentElement: { lang: 'uk', dataset: {} }, addEventListener() {} };
globalThis.localStorage = { getItem: () => null, setItem() {} };
const { noteOf } = await import('../web/assets/admin-journal.js');

test('a note is shown when it tells something', () => {
  const note = (action, text) => noteOf({ action, note: text });
  assert.equal(note('ban', 'реклама'), 'реклама');
  assert.equal(note('wallet.adjusted', '-20: помилка'), '-20: помилка');
  assert.equal(note('points.grant', '500'), '500');
  assert.equal(note('subscription.granted', '2:12'), 'рівень 2, 12 міс.');
  assert.match(note('subscription.trial', '1:1800000000000'), /^рівень 1, до .*2?7/);
  for (const [action, text] of [['timers.saved', '4'], ['packs.saved', 'true:false:10/50/20'], ['messaging.saved', 'enabled=true days=30'], ['foreign_support_saved', '2 1 0 3']]) assert.equal(note(action, text), '', action);
});

test('every action in the log has words', () => {
  const actions = new Set(files(join(root, 'crates/syrnykcast/src')).flatMap((file) => [...actionsIn(readFileSync(file, 'utf8'))]));
  // Names put together from parts, and the buttons of a person's card.
  for (const name of ['ban', 'timeout', 'filter_ban', 'filter_timeout', 'filter_immunity', 'filter_dismiss', 'ban_evasion_keep', 'ban_evasion_release', 'warn', 'shoutout', 'add_moderator', 'remove_moderator', 'add_vip', 'remove_vip', 'add_site_moderator', 'remove_site_moderator', 'add_site_vip', 'remove_site_vip']) actions.add(name);
  assert.ok(actions.size > 120, `only ${actions.size} actions found`);
  assert.deepEqual([...actions].filter((name) => !titles.has(name)).sort(), []);
});
