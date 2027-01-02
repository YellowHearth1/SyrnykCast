// WHEP player. The server sends the broadcaster's packets without transcoding.
import { api, siteAnswers } from './common.js';
import { t } from './i18n.js';
import { BLIND_LOOKS, blindLooks, nextStep, STABLE_CHECKS_TO_STEP_UP } from './quality-steps.js';

const RETRY_MS = 3000;
/** How long the server has to answer an offer. */
const ANSWER_MS = 20_000;
// After this many failed tries in a row the picture comes the backup way through the site.
const FAILURES_TO_FALL_BACK = 3;
const STATS_MS = 2000;
// Without known picture heights (codecs other than H.264) the qualities have only names.
const STEPS = ['high', 'medium', 'low'];
// Sound only: the server stops sending video to this viewer (requirement В-349).
const AUDIO = 'audio';
// A picture that stood this long in one look means that the network was away, not only slow.
const LONG_STOP_S = 1.5;
// A fixed picture height, «h:720» (1080p, 720p, 480p, 360p, 144p).
const HEIGHT = 'h:';

/** The network was away, and the chat's connection may have died with it (`steady-socket.js`). */
const doubtConnection = () => window.dispatchEvent(new Event('connection-doubted'));

/** The state of the broadcast the page was sent with, or `null`: the chat's connection tells the newer one. */
export function carriedStatus(frame) {
  try { return JSON.parse(frame.dataset.status); } catch { return null; }
}

export class Player {
  constructor({ video, message, latency, quality, frame, onFallback, onDirect }) {
    Object.assign(this, { video, message, latency, qualitySelect: quality, frame, onFallback, onDirect });
    // Failed tries since the last connection, and whether the backup way plays now.
    this.failures = 0;
    this.fellBack = false;
    // Looks in a row with video that never became a picture, and whether this browser is known to be so.
    this.blind = 0;
    this.noDecoder = false;
    this.unplayable = null;
    // What the player found out by itself and says until it passes; the page's own note is `notice`.
    this.trouble = '';
    // OBS is connected, but nothing comes from it and the picture stands; and the last words of `show`.
    this.silent = false;
    this.said = '';
    // The picture stood at the last look.
    this.stopped = false;
    this.pc = null;
    // The try to connect that is on its way; another one, or a stop, ends it.
    this.attempt = null;
    this.resource = null;
    this.mode = 'auto';
    // Picture heights of the broadcast's qualities, strongest first; empty while unknown.
    this.heights = [];
    // Index of the automatic choice in the current steps, 0 being the strongest.
    this.step = 0;
    // The strongest step this screen needs: a bigger picture would only load the device.
    this.cap = 0;
    // What the automatic choice remembers besides the step (`nextStep` in `quality-steps.js`).
    this.past = {};
    // The rates of the broadcast's qualities, in the order of `heights`.
    this.rates = [];
    // What the browser counted by the last look at this connection.
    this.counted = {};
    this.wanted = false;
    this.notice = '';
    // The quality the server last heard of for this connection, as JSON.
    this.sentQuality = '';
    // Nobody can see the picture: another tab, another program or a locked phone (requirement В-583).
    this.unseen = false;
    // The viewer went back in the recording (requirement В-733).
    this.away = false;
    quality?.addEventListener('change', () => this.chooseQuality(quality.value));
    // The player's size decides how big a picture is worth decoding (requirement В-491).
    if ('ResizeObserver' in window) new ResizeObserver(() => this.fitScreen()).observe(video);
  }

  setLive(live, returning = false, run = '') {
    this.frame?.classList.toggle('offline', !live);
    // The connection stays while OBS is silent, so the picture goes on the moment OBS is heard again.
    const silent = live && returning;
    if (silent !== this.silent) { this.silent = silent; this.show(this.said); }
    // The server was started anew and OBS is back already. The connection with the old one looks open for
    // some seconds more, and nothing comes through it.
    if (live && this.wanted && this.run && run && this.run !== run) { this.stop(); this.connect(); }
    if (live && !this.wanted) { this.wanted = true; this.failures = 0; this.fellBack = false; this.forgetDecoder(); this.connect(); }
    if (!live) { this.wanted = false; this.fellBack = false; this.stop(); this.show(t(returning ? 'returning' : 'waiting')); }
  }

  show(text) {
    this.said = text;
    // Somebody who went back in the recording watches another picture, and that one moves.
    const silent = this.silent && !this.away ? t('returning') : '';
    const shown = text || silent || this.trouble || this.notice || '';
    this.message.textContent = shown;
    this.message.hidden = !shown;
  }

  /**
   * Not one of the broadcast's qualities comes in a form this browser takes over WebRTC (В-498…В-500), or
   * `null` when one does. `codec` is its name for people; `lacking` means a browser without H.264 for live
   * video, as Firefox is for some minutes after its first start; `jerky` means B-frames, of which a browser
   * shows about one picture a second. The page says so at once and, when this lasts, takes the backup way:
   * ordinary video goes through another decoder, which takes more.
   */
  setUnplayable(reason) {
    if (JSON.stringify(reason) === JSON.stringify(this.unplayable)) return;
    const back = !reason && this.fellBack && this.unplayable;
    this.unplayable = reason;
    this.blind = 0;
    // The server's own qualities returned: the direct way is seconds nearer to the streamer.
    if (back) { this.fellBack = false; this.noDecoder = false; this.failures = 0; this.onDirect?.(); if (this.wanted) this.connect(); }
    this.notice = this.fellBack ? '' : this.unplayableWords();
    this.show('');
  }

  unplayableWords() {
    if (!this.unplayable) return '';
    if (this.unplayable.jerky) return t('jerky');
    return this.unplayable.lacking ? t('noDecoder') : t('unplayable').replace('{codec}', this.unplayable.codec);
  }

  /** Why the page took the backup way, for the note over it. */
  fallbackWords() {
    if (this.unplayable?.jerky) return t('fallbackJerky');
    if (this.unplayable && !this.unplayable.lacking) return t('fallbackUnplayable').replace('{codec}', this.unplayable.codec);
    return t(this.unplayable || this.noDecoder ? 'fallbackNoDecoder' : 'fallbackNote');
  }

  stop() {
    clearInterval(this.statsTimer);
    if (this.resource) fetch(this.resource, { method: 'DELETE', signal: AbortSignal.timeout?.(ANSWER_MS) }).catch(() => {});
    this.resource = null;
    this.run = '';
    this.sentQuality = '';
    this.attempt = null;
    this.pc?.close();
    this.pc = null;
  }

  retry() {
    this.stop();
    if (!this.wanted || this.locked) return;
    this.failures += 1;
    if (this.failures >= FAILURES_TO_FALL_BACK && this.fallBack()) return;
    this.show(t('connecting'));
    // When the broadcast drops, every player retries together; a spread keeps hundreds of offers
    // from reaching the server in the same moment.
    setTimeout(() => this.wanted && !this.attempt && !this.fellBack && this.connect(), RETRY_MS * (0.75 + Math.random() * 0.75));
  }

  /**
   * When WebRTC cannot reach the site (a network that closes both the UDP and the TCP media port,
   * or a browser without WebRTC), the page plays the newest pieces of the clip buffer through the
   * site itself, a few seconds later (`rewind.js`). `false` when there is no backup way.
   */
  fallBack() {
    if (!this.onFallback || this.fellBack) return false;
    this.fellBack = true;
    this.notice = '';
    this.show('');
    this.onFallback();
    return true;
  }

  /** This browser cannot play the backup way: WebRTC is tried again, as before. */
  fallbackUnavailable() {
    if (!this.fellBack) return;
    this.onFallback = null;
    this.fellBack = false;
    this.failures = 0;
    this.notice = this.unplayableWords();
    if (!this.wanted) return;
    if (typeof RTCPeerConnection === 'undefined') { this.show(t('noWebrtc')); return; }
    // The sound goes on over WebRTC, and the page says why there is no picture.
    if (this.noDecoder && !this.unplayable) this.trouble = t('noDecoder');
    this.retry();
  }

  async connect() {
    // A browser without WebRTC (some hardened or embedded ones) cannot play the live stream; it
    // says so once instead of trying again forever. Recordings still play: they need no WebRTC.
    if (typeof RTCPeerConnection === 'undefined') { if (!this.fallBack()) this.show(t('noWebrtc')); return; }
    this.show(t('connecting'));
    const attempt = {};
    this.attempt = attempt;
    // A viewer whose network is gone waits here. That is no reason for the backup way: it needs the
    // network just as much, and shows the stream later than the direct one.
    while (this.failures && !(await siteAnswers()) && attempt === this.attempt) await new Promise((resolve) => { setTimeout(resolve, RETRY_MS); });
    if (attempt !== this.attempt) return;
    const pc = new RTCPeerConnection({ bundlePolicy: 'max-bundle' });
    this.pc = pc;
    this.counted = {};
    pc.addTransceiver('video', { direction: 'recvonly' });
    pc.addTransceiver('audio', { direction: 'recvonly' });
    const stream = new MediaStream();
    pc.ontrack = (event) => {
      stream.addTrack(event.track);
      this.holdBack(event.receiver);
      this.video.srcObject = stream;
      if (!this.away) this.video.play().catch(() => {});
    };
    pc.onconnectionstatechange = () => {
      if (pc !== this.pc) return;
      if (pc.connectionState === 'connected') { this.failures = 0; this.show(''); this.startStats(); }
      if (['failed', 'closed', 'disconnected'].includes(pc.connectionState)) { doubtConnection(); this.retry(); }
    };
    try {
      await pc.setLocalDescription(await pc.createOffer());
      // The player is laid out by now: start with what this screen needs, not the strongest.
      this.fitScreen();
      const quality = this.chosenQuality();
      const start = typeof quality === 'string' ? quality : String(quality.height);
      const response = await fetch(`/whep?quality=${encodeURIComponent(start)}`, { method: 'POST', headers: { 'Content-Type': 'application/sdp' }, body: pc.localDescription.sdp, signal: AbortSignal.timeout?.(ANSWER_MS) });
      // The streamer shows this stream to signed-in people only: say so instead of trying again.
      if (response.status === 401) { this.stop(); this.locked = true; this.show(t('signInToWatch')); return; }
      if (!response.ok) throw new Error('whep');
      this.resource = response.headers.get('Location');
      this.run = response.headers.get('X-Server-Run') || '';
      await pc.setRemoteDescription({ type: 'answer', sdp: await response.text() });
      this.sendQuality();
    } catch {
      if (pc === this.pc) this.retry();
    }
  }

  /**
   * While nobody can see the picture the server sends only the sound, like music, and the
   * viewer's own choice of quality comes back as soon as the page is seen again (requirement В-583).
   */
  setUnseen(unseen) {
    if (this.unseen === unseen) return;
    this.unseen = unseen;
    this.sendQuality();
  }

  /**
   * While the viewer watches an earlier moment of the recording (requirement В-733) the server
   * sends only the sound and the picture stops; «Live» plays the broadcast again at once, with no
   * delay gathered in between, since a live connection never queues what was missed.
   */
  setAway(away) {
    if (this.away === away) return;
    this.away = away;
    if (this.silent) this.show(this.said);
    if (away) this.video.pause();
    else this.video.play().catch(() => {});
    this.sendQuality();
  }
  /** The qualities to step through: heights when the broadcast tells them, names otherwise. */
  steps() {
    return this.heights.length ? this.heights.map((height) => ({ height })) : STEPS;
  }

  /** The qualities of the broadcast that this browser plays, strongest first (`playableLayers`). */
  setLayers(layers) {
    const known = layers.every((layer) => layer.height > 0) ? layers.map((layer) => layer.height) : [];
    this.rates = known.length ? layers.map((layer) => layer.kbps || 0) : [];
    if (known.join() === this.heights.join()) return;
    const before = JSON.stringify(this.chosenQuality());
    this.heights = known;
    this.fitScreen(true, before);
  }

  /**
   * The weakest quality still at least as tall as the picture on screen, counting the screen's
   * pixel density: anything stronger costs the device work and traffic for nothing. A viewer who
   * asked the browser to save data starts from the lightest; in economy mode (В-486) the automatic
   * choice stays there, and only the viewer's own pick goes higher.
   */
  fitScreen(changed = false, before = JSON.stringify(this.chosenQuality())) {
    const steps = this.steps();
    const last = steps.length - 1;
    let cap = 0;
    const needed = this.video.clientHeight * (window.devicePixelRatio || 1);
    // A player not laid out yet (hidden, or before the first paint) sets no limit.
    if (this.heights.length && needed > 0) {
      const fitting = this.heights.map((height, index) => [height, index]).filter(([height]) => height >= needed);
      cap = fitting.length ? fitting[fitting.length - 1][1] : 0;
    } else if (window.innerWidth < 700) {
      cap = Math.min(1, last);
    }
    const economy = document.documentElement.classList.contains('economy');
    if (economy) cap = last;
    const grew = cap < this.cap;
    this.cap = cap;
    if ((changed || economy) && (navigator.connection?.saveData || economy)) this.step = last;
    else if (changed || this.step < cap) this.step = Math.max(this.step, cap);
    this.step = Math.min(this.step, last);
    // A bigger player (full screen) steps up soon, if the network keeps up.
    if (grew) this.past.stable = STABLE_CHECKS_TO_STEP_UP - 2;
    // Resizing happens often; the server hears only of a real change.
    if (this.mode === 'auto' && JSON.stringify(this.chosenQuality()) !== before) this.sendQuality();
  }

  /** The picture height the automatic choice uses now, when known. */
  autoHeight() {
    return this.heights[this.step] || 0;
  }

  chooseQuality(mode) {
    this.mode = mode;
    if (STEPS.includes(mode)) this.step = STEPS.indexOf(mode);
    this.frame?.classList.toggle('audio-only', mode === AUDIO);
    this.sendQuality();
  }

  /** The quality to ask the server for: a name or `{ height }`. */
  chosenQuality() {
    if (this.mode === AUDIO || this.unseen || this.away) return AUDIO;
    if (this.mode.startsWith(HEIGHT)) return { height: Number(this.mode.slice(HEIGHT.length)) };
    if (STEPS.includes(this.mode)) return this.mode;
    return this.steps()[this.step] || 'high';
  }

  sendQuality() {
    const quality = this.chosenQuality();
    const wanted = JSON.stringify(quality);
    // The server hears only of a change: the same choice again would be a request for nothing.
    if (this.resource && wanted !== this.sentQuality) {
      this.sentQuality = wanted;
      api(`${this.resource}/quality`, { method: 'POST', body: { quality } }).catch(() => { this.sentQuality = ''; });
    }
    this.qualitySelect?.dispatchEvent(new CustomEvent('auto-changed'));
  }

  /**
   * Asks the browser to show what comes at once, or on a network that loses packets to wait a little for
   * those sent again.
   */
  holdBack(receiver) {
    const ms = this.past.held || 0;
    if ('jitterBufferTarget' in receiver) receiver.jitterBufferTarget = ms;
    else if ('playoutDelayHint' in receiver) receiver.playoutDelayHint = ms / 1000;
  }

  startStats() {
    clearInterval(this.statsTimer);
    this.blind = 0;
    this.statsTimer = setInterval(() => this.readStats(), STATS_MS);
  }

  async readStats() {
    if (!this.pc) return;
    // Nothing comes that this browser takes, so there is no video to measure.
    if (this.unplayable) { this.cannotShow(1, 0); return; }
    const report = await this.pc.getStats();
    for (const entry of report.values()) {
      if (entry.type !== 'inbound-rtp' || entry.kind !== 'video') continue;
      // How much each number grew since the last look.
      const grew = (name) => { const now = entry[name] || 0, more = now - (this.counted[name] || 0); this.counted[name] = now; return more; };
      const lost = Math.max(grew('packetsLost'), 0);
      const received = grew('packetsReceived');
      const kbps = grew('bytesReceived') * 8 / STATS_MS;
      if (this.cannotShow(received, entry.framesDecoded)) return;
      // Frames the device dropped, how long frames waited in the jitter buffer, and stutters.
      const decoded = grew('framesDecoded');
      const dropped = grew('framesDropped');
      const delay = grew('jitterBufferDelay');
      const emitted = grew('jitterBufferEmittedCount');
      const freezes = grew('freezeCount');
      const frozen = grew('totalFreezesDuration');
      const stopped = !this.silent && this.chosenQuality() !== AUDIO && (decoded === 0 || frozen > LONG_STOP_S);
      if (stopped && !this.stopped) doubtConnection();
      this.stopped = stopped;
      this.adapt({
        lossRatio: received > 0 ? lost / (lost + received) : 0,
        droppedRatio: decoded + dropped > 0 ? dropped / (decoded + dropped) : 0,
        bufferMs: emitted > 0 ? (delay / emitted) * 1000 : 0,
        // A browser counts a stutter when it is over; while it lasts nothing is decoded.
        hurt: entry.freezeCount === undefined ? undefined : freezes > 0 || decoded === 0,
        kbps,
        silent: received === 0,
      });
      if (this.latency && entry.jitterBufferEmittedCount > 0) {
        const buffer = (entry.jitterBufferDelay / entry.jitterBufferEmittedCount) * 1000;
        this.latency.textContent = `${t('buffer')} ≈ ${Math.round(buffer)} мс`;
        this.latency.hidden = !new URLSearchParams(location.search).has('stats');
      }
    }
  }

  /**
   * Video comes and never becomes a picture, because this browser has no decoder for it, or none can
   * come at all (`setUnplayable`): the page takes the backup way, which plays through the decoder of
   * ordinary videos. Tells whether it did.
   */
  cannotShow(packets, frames) {
    if (this.noDecoder && frames > 0) this.forgetDecoder();
    const jerky = this.unplayable?.jerky;
    // Only the sound is asked for, or something was shown already (Chromium draws 2×2 black meanwhile).
    if (this.noDecoder || this.chosenQuality() === AUDIO || (this.video.videoWidth > 2 && !jerky)) { this.blind = 0; return false; }
    this.blind = blindLooks(this.blind, { packets, frames });
    // B-frames are known for certain; the server's own qualities still get a moment to begin.
    if (this.blind < (jerky ? BLIND_LOOKS / 2 : BLIND_LOOKS)) return false;
    this.noDecoder = true;
    if (!this.onFallback) { if (!this.unplayable) this.trouble = t('noDecoder'); this.show(''); return false; }
    this.stop();
    return this.fallBack();
  }

  /** A new broadcast, or a picture after all: the decoder may have come meanwhile. */
  forgetDecoder() {
    if (!this.noDecoder) return;
    this.noDecoder = false;
    this.trouble = '';
    this.show('');
  }

  /**
   * Steps down when the picture stutters because the network loses packets or falls behind, or when the
   * device drops frames, and back up after a calm half minute (longer after a try that failed), never
   * above what the screen needs (`quality-steps.js`).
   */
  adapt(seen) {
    // Without the picture nothing is lost or gained: the losses say nothing about the video.
    if (this.chosenQuality() === AUDIO) return;
    const receivers = this.pc?.getReceivers?.() || [];
    const cushions = receivers.some((receiver) => 'jitterBufferTarget' in receiver || 'playoutDelayHint' in receiver);
    // A quality the viewer chose is never changed, but the picture may wait for lost packets as well.
    const chosen = this.mode === 'auto' ? -1 : Math.max(this.heights.indexOf(this.chosenQuality().height), 0);
    const bounds = chosen < 0 ? { cap: this.cap, last: this.steps().length - 1 } : { cap: chosen, last: chosen };
    const { state: { step, ...past }, reason } = nextStep({ ...this.past, step: chosen < 0 ? this.step : chosen },
      { ...bounds, kbps: this.rates, cushions }, seen);
    const changed = past.held !== (this.past.held || 0);
    if (chosen < 0) this.step = step;
    this.past = past;
    if (changed) receivers.forEach((receiver) => this.holdBack(receiver));
    if (reason) this.sendQuality();
  }
}
