// The marks of a panel's text (web/assets/panel-text.js, В-572): bold, links and line sizes are
// read back as parts, nothing else becomes markup, and the buttons wrap exactly the selection.
import assert from 'node:assert/strict';
import test from 'node:test';
import { insertText, parsePanelText, wrapSelection } from '../web/assets/panel-text.js';

test('bold, a named link and a bare address become their own parts', () => {
  const [line] = parsePanelText('Граю **щовечора**, розклад [тут](https://example.org/a) і https://example.org/b.');
  assert.deepEqual(line.parts, [
    { kind: 'text', text: 'Граю ' },
    { kind: 'bold', text: 'щовечора' },
    { kind: 'text', text: ', розклад ' },
    { kind: 'link', text: 'тут', url: 'https://example.org/a' },
    { kind: 'text', text: ' і ' },
    { kind: 'link', text: 'example.org/b', url: 'https://example.org/b' },
    { kind: 'text', text: '.' },
  ]);
});

test('a line starting with # is larger and one with -# is smaller', () => {
  assert.deepEqual(parsePanelText('# Розклад\nзвичайний\n-# дрібно').map((line) => line.size), ['big', 'normal', 'small']);
  assert.equal(parsePanelText('# Розклад')[0].parts[0].text, 'Розклад');
});

test('markup and other schemes stay plain text', () => {
  const [line] = parsePanelText('<b>ні</b> [клік](javascript:alert(1)) **не закрито');
  assert.ok(line.parts.every((part) => part.kind === 'text'), JSON.stringify(line.parts));
});

test('the buttons wrap the selection and keep it selected', () => {
  assert.deepEqual(wrapSelection('Граю щовечора', 5, 13, 'bold'), { text: 'Граю **щовечора**', start: 7, end: 15 });
  assert.deepEqual(wrapSelection('розклад тут', 8, 11, 'link', 'https://example.org'), { text: 'розклад [тут](https://example.org)', start: 9, end: 12 });
  assert.equal(wrapSelection('один\nдва\nтри', 6, 7, 'big').text, 'один\n# два\nтри');
  assert.equal(wrapSelection('# один', 3, 4, 'small').text, '-# один');
});

test('the channel\'s emoji go by name, as in the chat, and the button puts one at the cursor', () => {
  assert.deepEqual(parsePanelText('Привіт :syrnyk: друзі')[0].parts, [
    { kind: 'text', text: 'Привіт ' },
    { kind: 'emote', name: 'syrnyk', text: ':syrnyk:' },
    { kind: 'text', text: ' друзі' },
  ]);
  assert.equal(parsePanelText(':котик_2:')[0].parts[0].name, 'котик_2');
  assert.ok(parsePanelText('о 20:00:00 і :a:')[0].parts.every((part) => part.kind === 'text'));
  assert.deepEqual(insertText('Привіт друзі', 7, 7, ':syrnyk: '), { text: 'Привіт :syrnyk: друзі', start: 16, end: 16 });
});
