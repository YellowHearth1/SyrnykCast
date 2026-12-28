// «Поповнити банку» (В-578, В-629): a viewer chooses a GIF, a sound, an answer in the running poll
// or a piece of a video, adds a few words and copies a comment for the jar. The comment carries
// short codes, because the bank's comment is short and takes no links; the site finds the choice by
// them when the donation comes. Loaded on the first press of the button.
import { api, el } from './common.js';
import { fill, t } from './i18n.js';
import { clock, readClock } from './request-dialog.js';

const formatted = (at, options) => new Intl.DateTimeFormat(document.documentElement.lang, options).format(new Date(at));
const time = (at) => formatted(at, { hour: '2-digit', minute: '2-digit' });
const day = (at) => formatted(at, { day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit' });

function dialogFor() {
  let dialog = document.getElementById('jar-dialog');
  if (!dialog) {
    dialog = el('dialog', { id: 'jar-dialog', class: 'wide', 'aria-label': t('jarButton') });
    document.body.append(dialog);
  }
  return dialog;
}

/** One part of the window with the least sum it asks for. */
const part = (title, least, ...children) => el('section', { class: 'stack-tight jar-part' },
  el('div', { class: 'row' }, el('h3', { class: 'grow', text: title }), el('span', { class: 'note', text: fill('jarLeast', { sum: least }) })), ...children);

/**
 * A choice of at most one thing: pressing the chosen one again takes it back. `draw` makes what is
 * on the button; `changed` hears every press.
 */
function pickOne(items, label, draw, className, changed) {
  let chosen = null;
  const buttons = items.map((item) => el('button', { type: 'button', class: className, 'aria-pressed': 'false', 'aria-label': label(item), title: label(item), onclick: () => {
    chosen = chosen === item ? null : item;
    buttons.forEach((button, index) => button.setAttribute('aria-pressed', String(items[index] === chosen)));
    changed();
  } }, ...draw(item)));
  const close = () => {
    chosen = null;
    for (const button of buttons) { button.disabled = true; button.setAttribute('aria-pressed', 'false'); }
    changed();
  };
  return { buttons, get: () => chosen, close };
}

/** The piece of a video: a link and two moments; the site answers with a code of the viewer's own. */
function videoPart(offer, changed) {
  let chosen = null;
  const { least, min_s: shortest, max_s: longest } = offer.video;
  const line = el('p', { class: 'note', role: 'status' });
  const link = el('input', { type: 'url', inputMode: 'url', placeholder: 'https://www.youtube.com/watch?v=…', autocomplete: 'off', spellcheck: false });
  const from = el('input', { value: '0:00', inputMode: 'numeric', size: 8 });
  const to = el('input', { value: clock(longest), inputMode: 'numeric', size: 8 });
  const show = (text, kind = 'note') => { line.className = kind; line.textContent = text; };
  const drop = () => { if (chosen) { chosen = null; show(''); changed(); } };
  for (const box of [link, from, to]) box.addEventListener('input', drop);
  const pick = el('button', { type: 'button', text: t('jarVideoPick'), onclick: async () => {
    const start = readClock(from.value);
    const end = readClock(to.value);
    if (start === null || end === null) { show(t('requestBadTime'), 'err'); return; }
    pick.disabled = true;
    try {
      chosen = await api('/api/v1/jar/video', { method: 'POST', body: { url: link.value, start_s: start, end_s: end } });
      show(fill('jarVideoPicked', { title: chosen.title, from: clock(chosen.start_s), to: clock(chosen.start_s + chosen.seconds), until: day(chosen.expires_at) }), 'good');
    } catch (error) { chosen = null; show(error.message, 'err'); } finally { pick.disabled = false; }
    changed();
  } });
  const node = part(t('jarVideo'), least,
    ...(!offer.signed_in ? [el('p', { class: 'note', text: t('jarVideoSignIn') })]
      : offer.video.waits_for_stream ? [el('p', { class: 'note', text: t('requestNotLive') })]
        : [
          el('label', { class: 'field' }, t('requestLink'), link),
          el('div', { class: 'row request-fragment' }, el('label', { class: 'field' }, t('requestFrom'), from), el('label', { class: 'field' }, t('requestTo'), to), pick),
          el('p', { class: 'note', text: fill('jarVideoHint', { min: clock(shortest), max: clock(longest) }) }),
          line,
        ]));
  return { node, get: () => chosen };
}

/** Everything in the window for one answer of the server. */
function content(offer, dialog) {
  const parts = [];
  const nodes = [];
  const add = (kind, picked, node) => { parts.push({ kind, get: picked.get }); nodes.push(node); };
  const redraw = () => draw();

  if (offer.gif) {
    const picked = pickOne(offer.gif.items, (gif) => gif.name, (gif) => [el('img', { src: `/avatars/${gif.hash}`, alt: '', loading: 'lazy', decoding: 'async' })], 'jar-gif', redraw);
    add('gif', picked, part('GIF', offer.gif.least, el('div', { class: 'jar-gifs', role: 'group', 'aria-label': 'GIF' }, ...picked.buttons)));
  }
  if (offer.sound) {
    const picked = pickOne(offer.sound.items, (sound) => sound.title, (sound) => [el('span', { text: sound.title })], 'jar-choice', redraw);
    // The sound code is large, so it loads with the first press of «Послухати».
    let stop = null;
    const listen = (sound) => el('button', { type: 'button', text: t('jarListen'), 'aria-label': `${t('jarListen')}: ${sound.title}`, onclick: async () => {
      stop?.();
      stop = await import('./alert-render.js').then((module) => module.playSound(sound.sound, 70)).catch(() => null);
    } });
    dialog.addEventListener('close', () => { stop?.(); stop = null; }, { once: true });
    add('sound', picked, part(t('jarSound'), offer.sound.least, el('ul', { class: 'jar-list' },
      ...offer.sound.items.map((sound, index) => el('li', { class: 'row' }, picked.buttons[index], listen(sound))))));
  }
  if (offer.vote) {
    const picked = pickOne(offer.vote.items, (answer) => answer.text, (answer) => [el('span', { text: answer.text })], 'jar-choice', redraw);
    const until = el('p', { class: 'note', text: `${offer.vote.question} ${fill('jarVoteUntil', { time: time(offer.vote.ends_at) })}` });
    // The codes of the answers work only while the poll runs.
    const over = setTimeout(() => { until.textContent = t('voteEnded'); picked.close(); }, Math.max(0, offer.vote.ends_at - Date.now()));
    dialog.addEventListener('close', () => clearTimeout(over), { once: true });
    add('vote', picked, part(t('jarVote'), offer.vote.least,
      until,
      el('div', { class: 'jar-list', role: 'group', 'aria-label': offer.vote.question }, ...picked.buttons)));
  }
  if (offer.video) {
    const picked = videoPart(offer, redraw);
    add('video', picked, picked.node);
  }

  const words = el('input', { autocomplete: 'off', oninput: redraw });
  const left = el('p', { class: 'note' });
  const comment = el('output', { class: 'code jar-comment' });
  const notes = el('div', { class: 'stack-tight', role: 'status' });
  const copy = el('button', { class: 'primary', type: 'button', text: t('jarCopy'), onclick: async () => {
    try {
      await navigator.clipboard.writeText(comment.textContent);
      copy.textContent = t('copied');
    } catch {
      // A page without HTTPS may not write to the clipboard: the text is selected to copy by hand.
      getSelection()?.selectAllChildren(comment);
    }
  } });

  function draw() {
    const chosen = parts.map(({ kind, get }) => ({ kind, item: get() })).filter(({ item }) => item);
    const codes = chosen.map(({ item }) => item.code);
    const room = offer.comment_chars - codes.reduce((sum, code) => sum + code.length + 1, 0);
    words.maxLength = room;
    const own = [...words.value.trim()].slice(0, room).join('');
    left.textContent = fill('jarLeft', { n: room - [...own].length, max: offer.comment_chars });
    comment.textContent = [...codes, own].filter(Boolean).join(' ');
    comment.hidden = !comment.textContent;
    copy.disabled = !comment.textContent;
    copy.textContent = t('jarCopy');
    const least = Math.max(0, ...chosen.map(({ kind }) => offer[kind].least));
    const has = (kind) => chosen.some((one) => one.kind === kind);
    notes.replaceChildren(...[
      least ? el('p', { text: fill('jarNeeded', { sum: least }) }) : null,
      has('video') && has('sound') ? el('p', { class: 'note', text: t('jarVideoSound') }) : null,
    ].filter(Boolean));
  }

  draw();
  return el('div', { class: 'stack' },
    el('div', { class: 'row' }, el('h2', { class: 'grow', text: offer.title || t('jarTitle') }), el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })),
    el('p', { text: t('jarIntro') }),
    ...nodes,
    el('label', { class: 'field' }, t('jarWords'), words), left,
    comment, notes,
    el('div', { class: 'row wrap' }, copy, el('a', { class: 'button support-button', href: offer.url, rel: 'noopener noreferrer', target: '_blank', text: t('jarOpen') })),
    el('p', { class: 'note', text: t('jarNoRefund') }));
}

/** Opens the window; `jar` is the title and the address the page already knows. */
export async function openJar(jar) {
  const dialog = dialogFor();
  const offer = await api('/api/v1/jar/choices').catch(() => null);
  // Turned off a moment ago: the jar itself still works.
  dialog.replaceChildren(content(offer || { ...jar, comment_chars: 160 }, dialog));
  if (!dialog.open) dialog.showModal();
}
