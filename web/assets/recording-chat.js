// The chat of a broadcast beside its recording: what people wrote appears at the moment it was
// written, and going back or forward in the recording moves the chat with it. It loads in pieces
// of ten minutes, and only when the owner shows it («Записи етерів» in the creator's panel).
import { api, el } from './common.js';
import { t } from './i18n.js';
import { channelEmotes, emotesWith, noticeText, readableNameColor, richNodes } from './chat.js';
import { blockedPeople, personKey } from './blocked-people.js';

/** Messages on the page at once; older ones leave from the top. */
const SHOWN = 150;
/** Seconds of chat seen before the moment the viewer jumps to. */
const BEFORE = 60;
/** The next piece loads this many seconds before the loaded one ends. */
const AHEAD = 30;

/** After a failed load the next try waits this long. */
const RETRY_MS = 10_000;

/** How many messages of the sorted list were written by `time`. */
export function writtenBy(messages, time) {
  let low = 0;
  let high = messages.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (messages[middle].at <= time) low = middle + 1; else high = middle;
  }
  return low;
}

export class RecordingChat {
  constructor(list) {
    this.list = list;
    this.emotes = null;
    this.reset(0);
  }

  reset(id) {
    this.id = id;
    this.messages = [];
    // The seconds of the recording whose chat is loaded.
    this.from = 0;
    this.until = 0;
    this.shown = 0;
    this.time = 0;
    this.ended = false;
    this.loading = null;
    this.list.replaceChildren();
  }

  async open(id) {
    this.reset(id);
    if (this.emotes) return;
    const answer = await api('/api/v1/emotes').catch(() => ({ emotes: [] }));
    this.emotes = channelEmotes(new Map(answer.emotes.map((emote) => [emote.name, emote])), answer.kept_for_subscribers);
  }

  /** Shows the chat as it was at this second of the recording. */
  show(time) {
    if (!this.id || !this.emotes) return;
    this.time = time;
    if (time < this.from || time > this.until || !this.until) { this.load(Math.max(0, time - BEFORE), true); return; }
    if (time > this.until - AHEAD && !this.ended) this.load(this.until, false);
    const written = writtenBy(this.messages, time);
    if (written === this.shown) return;
    // Forward adds the new lines; back draws the chat of that moment again.
    const start = written > this.shown ? Math.max(this.shown, written - SHOWN) : Math.max(0, written - SHOWN);
    const nodes = this.messages.slice(start, written).map((message) => this.line(message));
    if (written > this.shown && start === this.shown) this.list.append(...nodes); else this.list.replaceChildren(...nodes);
    while (this.list.childElementCount > SHOWN) this.list.firstElementChild.remove();
    this.shown = written;
    this.list.scrollTop = this.list.scrollHeight;
  }

  /** Loads the piece that begins at `from`: in place of the loaded one, or after it. */
  load(from, instead) {
    if (this.loading || Date.now() < (this.retryAt || 0)) return;
    const { id } = this;
    this.loading = api(`/api/v1/recordings/${id}/chat?from=${from}`).then((piece) => {
      if (id !== this.id) return;
      const blocked = new Set(blockedPeople().map((item) => item.key));
      const fresh = piece.messages.filter((message) => !blocked.has(personKey(message)));
      if (instead) { this.messages = fresh; this.from = from; this.shown = 0; this.list.replaceChildren(); } else this.messages.push(...fresh);
      this.ended = piece.until <= this.until && !instead;
      this.until = piece.until;
      this.loading = null;
      // A paused recording says nothing more by itself: show what has just loaded.
      this.show(this.time);
    }).catch(() => { this.loading = null; this.retryAt = Date.now() + RETRY_MS; });
  }

  line(message) {
    if (message.notice) return el('p', { class: 'recording-line notice', text: noticeText(message) });
    const name = el('b', { text: message.author });
    if (message.name_color) name.style.color = readableNameColor(message.name_color);
    const words = message.sticker ? [el('em', { text: message.sticker.name })] : message.clip ? [el('em', { text: message.clip.title })]
      : richNodes(message.text, emotesWith(this.emotes, message.own_emotes));
    return el('p', { class: 'recording-line' }, name, ': ', ...words);
  }
}

/** The words over the chat. */
export const chatTitle = () => t('recChat');
