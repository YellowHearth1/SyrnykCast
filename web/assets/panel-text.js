// The text of a panel under the stream (В-572): a few marks the owner adds with the buttons over
// the selected text, and nothing else. `**жирний**` is bold, `[текст](https://…)` is a link, a line
// that starts with `# ` is larger and one that starts with `-# ` is smaller. Bare addresses become
// links as before, and `:name:` is the channel's emoji of that name, as in the chat. Everything
// else stays plain text, so no mark can bring in markup of its own.

/** Only these addresses become links; the page sends outside ones through its warning first. */
const LINK = /\[([^\]\n]{1,200})\]\((https?:\/\/[^\s)<>"«»]{1,500})\)/;
const BOLD = /\*\*([^*\n]{1,500})\*\*/;
const BARE = /https?:\/\/[^\s<>"«»]+/;
const EMOTE = /:(\p{L}[\p{L}\p{N}_]{1,31}):/u;

/** Splits one line into plain, bold and link parts, in order. */
function lineParts(line) {
  const parts = [];
  let rest = line;
  while (rest) {
    const found = [LINK, BOLD, BARE, EMOTE]
      .map((pattern, order) => ({ order, match: rest.match(pattern) }))
      .filter(({ match }) => match)
      .sort((a, b) => a.match.index - b.match.index || a.order - b.order)[0];
    if (!found) { parts.push({ kind: 'text', text: rest }); break; }
    const { match, order } = found;
    if (match.index > 0) parts.push({ kind: 'text', text: rest.slice(0, match.index) });
    let used = match[0];
    if (order === 0) parts.push({ kind: 'link', text: match[1], url: match[2] });
    else if (order === 1) parts.push({ kind: 'bold', text: match[1] });
    else if (order === 3) parts.push({ kind: 'emote', name: match[1], text: match[0] });
    else {
      // A full stop or bracket right after an address belongs to the sentence.
      used = match[0].replace(/[.,;:!?)\]]+$/, '');
      parts.push({ kind: 'link', text: used.replace(/^https?:\/\//, ''), url: used });
    }
    rest = rest.slice(match.index + used.length);
  }
  return parts;
}

/** The panel's text as lines, each with its size (`big`, `small` or `normal`) and its parts. */
export function parsePanelText(text) {
  return String(text || '').split('\n').map((raw) => {
    const size = raw.startsWith('# ') ? 'big' : raw.startsWith('-# ') ? 'small' : 'normal';
    const line = size === 'big' ? raw.slice(2) : size === 'small' ? raw.slice(3) : raw;
    return { size, parts: lineParts(line) };
  });
}

/** Wraps the selected part of `value` in a mark; returns the new text and the new selection. */
export function wrapSelection(value, start, end, mark, url = '') {
  const before = value.slice(0, start);
  const chosen = value.slice(start, end);
  const after = value.slice(end);
  if (mark === 'bold') {
    const text = `${before}**${chosen}**${after}`;
    return { text, start: start + 2, end: end + 2 };
  }
  if (mark === 'link') {
    const text = `${before}[${chosen}](${url})${after}`;
    return { text, start: start + 1, end: end + 1 };
  }
  // Size marks act on the whole lines the selection touches.
  const lineStart = value.lastIndexOf('\n', start - 1) + 1;
  const lineEnd = value.indexOf('\n', end) === -1 ? value.length : value.indexOf('\n', end);
  const prefix = mark === 'big' ? '# ' : '-# ';
  const lines = value.slice(lineStart, lineEnd).split('\n')
    .map((line) => line.replace(/^(-# |# )/, ''))
    .map((line) => `${prefix}${line}`);
  const block = lines.join('\n');
  const text = `${value.slice(0, lineStart)}${block}${value.slice(lineEnd)}`;
  return { text, start: lineStart, end: lineStart + block.length };
}

/** Puts `insert` in place of the selection, with the cursor after it. */
export function insertText(value, start, end, insert) {
  const text = `${value.slice(0, start)}${insert}${value.slice(end)}`;
  const at = start + insert.length;
  return { text, start: at, end: at };
}
