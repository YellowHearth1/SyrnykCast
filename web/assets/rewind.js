// Going back in a live broadcast, as on Twitch and YouTube (requirement В-733). It works while the
// site records the broadcast (В-708): complete parts of the recording play as ordinary MP4 files,
// and the last minutes — the part still being written — come from the live window, short pieces
// of fragmented MP4 the browser's media source plays. The live picture keeps its own connection:
// while the viewer is back in time the server sends it only the sound, which stays silent, so the
// broadcast's delay never grows, and «Live» brings the picture back at once. What plays is the
// recording, in the quality the site's owner chose for it, and the player says so.
import { api, $, setIcon } from './common.js';
import { t } from './i18n.js';
import { partAt, clock } from './recording-player.js';

// How often the state is read: while the controls are in sight or a recording plays, while playing
// the newest minutes, and while nobody touches the player (В-706).
const POLL_MS = 5000;
const EDGE_POLL_MS = 2000;
const REST_POLL_MS = 60_000;
// «Back» jumps this far.
const BACK_SECONDS = 10;
// Closer than this to the newest recorded moment counts as live.
const LIVE_MARGIN = 3;
// The backup way plays this far behind the newest piece, so the next piece is there in time.
const FALLBACK_BEHIND = 4;
// A picture that has not moved this long on the backup way gets a new media source.
const FALLBACK_RESTART_MS = 6000;
// The media source keeps this much ahead of the picture, and drops what is older than this.
const AHEAD_SECONDS = 20;
const BEHIND_SECONDS = 30;
const MediaSourceType = window.ManagedMediaSource || window.MediaSource;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const sequence = (file) => Number(/(\d+)/.exec(file)?.[1] ?? -1);

/** Appends bytes to a source buffer and waits until it took them. */
function append(buffer, bytes) {
  return new Promise((resolve, reject) => {
    const done = () => { buffer.removeEventListener('updateend', done); buffer.removeEventListener('error', failed); resolve(); };
    const failed = () => { buffer.removeEventListener('updateend', done); buffer.removeEventListener('error', failed); reject(new Error('append')); };
    buffer.addEventListener('updateend', done);
    buffer.addEventListener('error', failed);
    buffer.appendBuffer(bytes);
  });
}

function removeRange(buffer, start, end) {
  if (end <= start || buffer.updating) return Promise.resolve();
  return new Promise((resolve) => {
    buffer.addEventListener('updateend', resolve, { once: true });
    try { buffer.remove(start, end); } catch { resolve(); }
  });
}

async function bytes(url) {
  const response = await fetch(url, { cache: 'no-store' });
  if (!response.ok) throw new Error(String(response.status));
  return response.arrayBuffer();
}

export class Rewind {
  constructor({ frame, liveVideo, player }) {
    Object.assign(this, { frame, liveVideo, player });
    this.video = $('#rewind-video', frame);
    this.bar = $('#rewind-bar', frame);
    this.seek = $('#rewind-seek', frame);
    this.note = $('#rewind-note', frame);
    this.pill = $('#rewind-pill', frame);
    this.back = $('#rewind-back', frame);
    this.play = $('#rewind-play', frame);
    this.time = $('#rewind-time', frame);
    this.clip = $('#clip', frame);
    this.upscaleButton = $('#upscale', frame);
    // Sharper enlargement of the recording (В-734), loaded with the first jump back.
    this.upscaler = null;
    this.upscaleWanted = false;
    this.toLiveButton = $('#to-live', frame);
    // WebRTC does not reach the site: the newest pieces play instead of the live picture.
    this.fallback = false;
    this.state = null;
    this.live = false;
    this.away = false;
    // Which recording the picture comes from: 'parts', 'window', 'buffer' or ''.
    this.source = '';
    this.partIndex = -1;
    // A new token stops the media source's loop of an earlier jump.
    this.token = null;
    // The recording wanted is still on its way, and whether it stays paused once it has come.
    this.coming = false;
    this.paused = false;
    this.timer = null;
    // When the state was read; a jump asks again when it is older than POLL_MS.
    this.readAt = -Infinity;
    this.noteTimer = null;
    this.back.setAttribute('aria-label', t('rewindBack'));
    this.back.title = t('rewindBack');
    this.seek.setAttribute('aria-label', t('rewindSeek'));
    this.toLiveButton.textContent = t('rewindLive');
    this.clip.setAttribute('aria-label', t('clipTitle'));
    this.clip.title = t('clipTitle');
    this.clip.addEventListener('click', () => this.openClip());
    this.upscaleButton.addEventListener('click', () => {
      this.upscaleWanted = !this.upscaleWanted;
      localStorage.setItem('syrnyk-upscale', this.upscaleWanted ? '1' : '0');
      this.applyUpscale();
    });
    this.back.addEventListener('click', () => this.stepBack());
    this.play.addEventListener('click', () => this.togglePlay());
    this.toLiveButton.addEventListener('click', () => this.toLive());
    this.seek.addEventListener('input', () => this.showTime(Number(this.seek.value)));
    // A paused recording stays paused where it is moved to, even next to the live edge.
    this.seek.addEventListener('change', () => this.goTo(Number(this.seek.value), { paused: this.away && !this.plays() }));
    this.video.addEventListener('timeupdate', () => this.showPosition());
    this.video.addEventListener('play', () => this.drawPlay());
    this.video.addEventListener('pause', () => this.drawPlay());
    this.video.addEventListener('ended', () => this.partEnded());
    this.video.addEventListener('loadedmetadata', () => this.draw());
    window.addEventListener('resize', () => this.draw());
    // The controls come into sight: what they show has to be of now.
    for (const type of ['pointerenter', 'pointerdown', 'focusin']) frame.addEventListener(type, () => this.current(), { passive: true });
    document.addEventListener('visibilitychange', () => { if (!document.hidden) this.current(); });
    // The sound buttons belong to the live picture; the recording follows them.
    liveVideo.addEventListener('volumechange', () => this.followSound());
  }

  /** Called with every status of the site. */
  setLive(live) {
    if (live === this.live) return;
    this.live = live;
    this.back.hidden = !live;
    if (!live) {
      this.fallback = false;
      clearInterval(this.fallbackTimer);
      this.toLive();
      clearTimeout(this.timer);
      this.state = null;
      this.draw();
      return;
    }
    this.refresh();
  }

  /** Reads the state again when it is old. */
  async current() {
    if (this.live && performance.now() - this.readAt > POLL_MS) await this.refresh();
  }

  /** How long the state is good for. A page nobody sees asks for nothing until it is seen again. */
  pause() {
    if (this.away) return this.source === 'parts' ? POLL_MS : EDGE_POLL_MS;
    if (this.fallback) return POLL_MS;
    if (document.hidden) return Infinity;
    if (!this.state || this.state.reason === 'waiting') return POLL_MS;
    return this.frame.matches(':hover, :focus-within, .show-controls') ? POLL_MS : REST_POLL_MS;
  }

  async refresh() {
    clearTimeout(this.timer);
    this.readAt = performance.now();
    const before = this.state?.recording;
    this.state = await api('/api/v1/rewind').catch(() => this.state);
    // A new recording means the one being watched has ended: back to the broadcast.
    if (this.away && before && this.state?.recording !== before) this.toLive();
    this.startFallback();
    this.draw();
    clearTimeout(this.timer);
    const pause = this.pause();
    if (this.live && pause < Infinity) this.timer = setTimeout(() => this.refresh(), pause);
  }

  /**
   * The player could not reach the site over WebRTC (requirement В-45, the backup way that LL-HLS
   * was planned for): the newest pieces of the clip buffer or the live window play through the
   * site's own address, a few seconds behind, until the broadcast ends.
   */
  useFallback() {
    this.fallback = true;
    this.refresh();
  }

  /** The direct way works again, so the backup one is over. */
  endFallback() {
    if (!this.fallback) return;
    this.fallback = false;
    clearInterval(this.fallbackTimer);
    this.toLive();
    this.draw();
  }

  /**
   * On the backup way the picture should stay a few seconds behind the newest piece. A media
   * source that stalls with pieces ahead, or a viewer who fell far behind, is moved on to them.
   */
  watchFallback() {
    clearInterval(this.fallbackTimer);
    let last = -1;
    let moved = Date.now();
    this.fallbackTimer = setInterval(() => {
      if (!this.fallback || !this.away || this.source === 'parts' || this.video.paused) { last = -1; moved = Date.now(); return; }
      const now = this.video.currentTime;
      if (now !== last) moved = Date.now();
      // Nothing moved for a while: a new media source from the newest pieces.
      else if (Date.now() - moved > FALLBACK_RESTART_MS) { moved = Date.now(); last = -1; this.goTo(this.edge() - FALLBACK_BEHIND); return; }
      const ranges = this.video.buffered;
      if (!ranges.length) { last = now; return; }
      const end = ranges.end(ranges.length - 1);
      if (end - now > FALLBACK_BEHIND * 3) this.video.currentTime = Math.max(ranges.start(ranges.length - 1), end - FALLBACK_BEHIND);
      // Stuck with pieces ahead: a small step forward starts the decoder again.
      else if (now === last && end > now + 1) this.video.currentTime = Math.min(end - 0.2, now + 0.5);
      last = this.video.currentTime;
    }, 1000);
  }

  startFallback() {
    if (!this.fallback || !this.live || this.away || !this.state) return;
    const pieces = this.bufferPieces().length || (this.windowPlays() && this.state.window?.pieces?.length);
    if (pieces) { this.goTo(this.edge() - FALLBACK_BEHIND); this.watchFallback(); return; }
    // Pieces this browser cannot play, or none at all on this site: WebRTC it is.
    const mime = this.state.buffer?.mime || this.state.window?.mime;
    if (this.state.reason === 'off' || (mime && !MediaSourceType?.isTypeSupported?.(mime))) {
      this.fallback = false;
      this.player.fallbackUnavailable();
    }
  }

  /** Whether the newest minutes play here: the browser has a media source for their codecs. */
  windowPlays() {
    const mime = this.state?.window?.mime;
    return Boolean(mime && MediaSourceType?.isTypeSupported?.(mime));
  }

  /**
   * The clip buffer's pieces when this browser plays them: the last minutes at the broadcast's own
   * quality, from the server's memory (requirements В-119, В-122).
   */
  bufferPieces() {
    const buffer = this.state?.buffer;
    return buffer?.pieces?.length && MediaSourceType?.isTypeSupported?.(buffer.mime) ? buffer.pieces : [];
  }

  /** The newest moment on the recording's timeline this browser can play. */
  edge() {
    const pieces = this.state?.window?.pieces || [];
    const parts = this.state?.parts || [];
    const buffer = this.bufferPieces();
    const windowEnd = this.windowPlays() && pieces.length ? pieces[pieces.length - 1].end : 0;
    const bufferEnd = buffer.length ? buffer[buffer.length - 1].end : 0;
    return Math.max(windowEnd, bufferEnd, parts.length ? parts[parts.length - 1].end : 0);
  }

  /** The picture height at a moment: the buffer's where it holds the moment, else the recording's. */
  heightAt(at) {
    const buffer = this.bufferPieces();
    return buffer.length && at >= buffer[0].start ? this.state.buffer.height || 0 : this.state?.height || 0;
  }

  available() {
    return Boolean(this.state && !this.state.reason && this.edge() > 0);
  }

  position() {
    if (!this.away) return this.edge();
    if (this.source === 'parts') return (this.state?.parts?.[this.partIndex]?.start || 0) + this.video.currentTime;
    return this.video.currentTime;
  }

  draw() {
    const can = this.live && this.available();
    this.bar.hidden = !can;
    const edge = this.edge();
    this.seek.max = String(Math.max(1, Math.floor(edge)));
    if (!this.seek.matches(':active')) this.seek.value = String(Math.floor(this.away ? this.position() : edge));
    const height = this.source === 'buffer' ? this.state?.buffer?.height || 0 : this.state?.height || 0;
    const words = this.fallback ? ['fallbackQuality', 'fallbackQualityUnknown'] : ['rewindQuality', 'rewindQualityUnknown'];
    this.pill.textContent = height ? t(words[0]).replace('{h}', String(height)) : t(words[1]);
    // Says to tests what plays: complete parts, the window or the clip buffer.
    this.video.dataset.source = this.away ? this.source : '';
    this.pill.hidden = !this.away;
    this.play.hidden = !can;
    this.clip.hidden = !can;
    // Offered only when the recording is drawn bigger than it is (480p on a 1080p screen).
    const shown = this.video.clientHeight * (window.devicePixelRatio || 1);
    const enlarged = this.video.videoHeight > 0 && this.video.videoHeight < shown * 0.95;
    this.upscaleButton.hidden = !(this.away && this.upscaler?.supported && enlarged);
    const label = t(this.upscaleWanted ? 'upscaleOn' : 'upscaleOff');
    this.upscaleButton.setAttribute('aria-label', label);
    this.upscaleButton.title = `${label}. ${t('upscaleNote')}`;
    this.upscaleButton.setAttribute('aria-pressed', String(this.upscaleWanted));
    this.pill.title = t('upscaleNote');
    this.time.hidden = !this.away;
    this.toLiveButton.hidden = !this.away;
    this.frame.classList.toggle('rewound', this.away);
    this.video.dataset.fallback = this.fallback && this.away ? 'yes' : '';
    if (this.fallback && this.away) { clearTimeout(this.noteTimer); this.note.textContent = this.player.fallbackWords(); this.note.dataset.fallback = 'yes'; this.note.hidden = false; }
    else if (this.note.dataset.fallback) { delete this.note.dataset.fallback; this.note.hidden = true; }
    this.drawPlay();
    this.showPosition();
  }

  /** Whether the recording plays, or will as soon as it has come: until then the browser calls it paused. */
  plays() {
    return this.coming ? !this.paused : !this.video.paused;
  }

  /** What was wanted has come: it plays, unless the viewer paused it meanwhile. */
  come() {
    this.coming = false;
    if (this.paused) this.drawPlay(); else this.video.play().catch(() => {});
  }

  drawPlay() {
    const playing = this.away ? this.plays() : true;
    setIcon(this.play, playing ? 'pause' : 'play');
    const label = playing ? t('rewindPause') : t('rewindPlay');
    this.play.setAttribute('aria-label', label);
    this.play.title = label;
  }

  showPosition() {
    if (!this.away) return;
    const at = this.position();
    if (!this.seek.matches(':active')) this.seek.value = String(Math.floor(at));
    this.showTime(at);
  }

  showTime(at) {
    this.time.textContent = `${clock(at)} / ${clock(this.edge())}`;
  }

  /** Why going back is not possible, in a note under the picture for a few seconds. */
  explain() {
    const reason = this.state?.reason || (this.state ? 'unsupported' : 'waiting');
    const words = { off: 'rewindOff', waiting: 'rewindWaiting', stopped: 'rewindStopped', unsupported: 'rewindUnsupported' };
    this.note.textContent = t(words[reason] || 'rewindWaiting');
    delete this.note.dataset.fallback;
    this.note.hidden = false;
    clearTimeout(this.noteTimer);
    this.noteTimer = setTimeout(() => { this.note.hidden = true; }, 8000);
  }

  async stepBack() {
    await this.current();
    if (!this.available()) { this.explain(); this.refresh(); return; }
    this.goTo(this.position() - BACK_SECONDS);
  }

  async togglePlay() {
    if (!this.away) {
      await this.current();
      this.goTo(this.edge() - 1, { paused: true });
      return;
    }
    if (this.coming) { this.paused = !this.paused; this.drawPlay(); return; }
    if (this.video.paused) this.video.play().catch(() => {});
    else this.video.pause();
  }

  /** A clip ending at the moment on screen (live: the newest recorded moment). */
  openClip() {
    if (!this.available()) { this.explain(); return; }
    const end = this.position();
    import('./clip-panel.js').then(({ openClipPanel }) => openClipPanel({ after: this.frame, end, height: this.heightAt(Math.max(0, end - 1)), source: { live: true } }));
  }

  async setupUpscale() {
    if (this.upscaler) return;
    const { Upscaler, weakDevice } = await import('./fsr.js');
    if (this.upscaler) return;
    this.upscaler = new Upscaler(this.video, $('#upscale-canvas', this.frame));
    const saved = localStorage.getItem('syrnyk-upscale');
    this.upscaleWanted = saved ? saved === '1' : !weakDevice();
    this.applyUpscale();
  }

  applyUpscale() {
    this.upscaler?.setEnabled(this.away && this.upscaleWanted);
    this.draw();
  }

  followSound() {
    this.video.volume = this.liveVideo.volume;
    this.video.muted = this.liveVideo.muted;
  }

  /** Plays the recording from `seconds` on its timeline. */
  goTo(seconds, { paused = false } = {}) {
    if (!this.available()) { this.explain(); return; }
    const edge = this.edge();
    if (seconds >= edge - LIVE_MARGIN && !paused && !this.fallback) { this.toLive(); return; }
    const at = Math.max(0, Math.min(seconds, edge - 0.5));
    if (!this.away) {
      this.away = true;
      this.followSound();
      this.video.hidden = false;
      // The broadcast's connection keeps only its sound, silent, so «Live» is instant.
      this.player.setAway(true);
      this.setupUpscale().then(() => this.applyUpscale()).catch(() => {});
    }
    this.paused = paused;
    // The clip buffer holds the last minutes at the broadcast's own quality. Elsewhere complete
    // parts are plain files that every browser plays; the window (a media source) only holds what
    // no part holds yet.
    const buffer = this.bufferPieces();
    const pieces = this.state.window?.pieces || [];
    const parts = this.state.parts || [];
    const partsEnd = parts.length ? parts[parts.length - 1].end : 0;
    if (buffer.length && at >= buffer[0].start) this.playMedia('buffer', at);
    else if (at >= partsEnd - 0.05 && this.windowPlays() && pieces.length && at >= pieces[0].start) this.playMedia('window', at);
    else this.playParts(at);
    this.draw();
    this.refresh();
  }

  playParts(at) {
    this.stopWindow();
    const parts = this.state?.parts || [];
    const index = partAt(parts, at);
    if (index < 0) return;
    this.source = 'parts';
    this.partIndex = index;
    const offset = Math.max(0, at - parts[index].start);
    // A later jump replaces this one before the part has loaded.
    const token = {};
    this.token = token;
    this.coming = true;
    this.video.src = `/api/v1/rewind/parts/${index}`;
    this.video.addEventListener('loadedmetadata', () => {
      if (token !== this.token) return;
      this.video.currentTime = offset;
      this.come();
    }, { once: true });
  }

  /** A part ended: the next one, or the newest minutes from the live window. */
  partEnded() {
    if (!this.away || this.source !== 'parts') return;
    const parts = this.state?.parts || [];
    const end = parts[this.partIndex]?.end || 0;
    this.paused = false;
    const buffer = this.bufferPieces();
    if (this.partIndex + 1 < parts.length) this.playParts(end + 0.01);
    else if (buffer.length && end >= buffer[0].start) this.playMedia('buffer', end);
    else if (this.windowPlays()) this.playMedia('window', end);
    else this.toLive();
    this.drawPlay();
  }

  stopWindow() {
    this.token = null;
    this.coming = false;
    if (this.mediaUrl) URL.revokeObjectURL(this.mediaUrl);
    this.mediaUrl = '';
  }

  /**
   * The newest minutes: the pieces of the live window (`window`) or of the clip buffer (`buffer`)
   * go into a media source one after another. The buffer's pieces keep their own media times, so
   * the source moves them onto the recording's timeline by the offset the server gives.
   */
  async playMedia(kind, at) {
    this.stopWindow();
    const token = {};
    this.token = token;
    this.coming = true;
    this.source = kind;
    const listed = () => (kind === 'buffer' ? this.state?.buffer?.pieces : this.state?.window?.pieces) || [];
    const number = (piece) => (kind === 'buffer' ? piece.seq : sequence(piece.file));
    const address = (piece) => `/api/v1/rewind/${kind}/${kind === 'buffer' ? piece.seq : piece.file}`;
    const media = new MediaSourceType();
    // Apple's managed media source plays only when the picture is not sent to another screen.
    if (window.ManagedMediaSource) this.video.disableRemotePlayback = true;
    this.mediaUrl = URL.createObjectURL(media);
    this.video.src = this.mediaUrl;
    await new Promise((resolve) => media.addEventListener('sourceopen', resolve, { once: true }));
    if (token !== this.token) return;
    try {
      const buffer = media.addSourceBuffer(kind === 'buffer' ? this.state.buffer.mime : this.state.window.mime);
      await append(buffer, await bytes(`/api/v1/rewind/${kind}/init.mp4`));
      if (kind === 'buffer') buffer.timestampOffset = this.state.buffer.offset;
      const pieces = listed();
      const first = pieces.find((piece) => at < piece.end) || pieces[pieces.length - 1];
      let next = number(first);
      let started = false;
      while (token === this.token) {
        const known = listed();
        const ahead = started ? this.bufferedEnd() - this.video.currentTime : 0;
        if (ahead > AHEAD_SECONDS) { await sleep(500); continue; }
        // The window or the buffer moved on past the piece wanted: its oldest piece follows.
        if (known.length && number(known[0]) > next) next = number(known[0]);
        // The buffer started over (a new session of OBS): its pieces need a new media source.
        if (known.length && number(known[known.length - 1]) + 1 < next) {
          if (this.fallback) this.goTo(this.edge() - FALLBACK_BEHIND);
          else this.toLive();
          return;
        }
        const piece = known.find((item) => number(item) === next);
        if (!piece) { await sleep(EDGE_POLL_MS); continue; }
        const data = await bytes(address(piece)).catch(() => null);
        if (token !== this.token) return;
        if (!data) { await sleep(500); continue; }
        await append(buffer, data);
        next += 1;
        if (!started) {
          started = true;
          this.video.currentTime = Math.max(at, piece.start);
          this.come();
        }
        await removeRange(buffer, 0, this.video.currentTime - BEHIND_SECONDS);
      }
    } catch {
      // A codec the source refused or a piece that could not be read: the broadcast instead.
      if (token === this.token) {
        if (this.fallback) { this.fallback = false; clearInterval(this.fallbackTimer); this.player.fallbackUnavailable(); }
        this.toLive();
      }
    }
  }

  bufferedEnd() {
    const ranges = this.video.buffered;
    return ranges.length ? ranges.end(ranges.length - 1) : 0;
  }

  /** Back to the broadcast; on the backup way, to its newest moment. */
  toLive() {
    if (this.fallback && this.live && this.available()) { this.goTo(this.edge() - FALLBACK_BEHIND); return; }
    if (!this.away) return;
    this.away = false;
    this.source = '';
    this.stopWindow();
    this.video.pause();
    this.video.removeAttribute('src');
    this.video.load();
    this.video.hidden = true;
    this.upscaler?.setEnabled(false);
    this.player.setAway(false);
    this.draw();
    if (this.live) this.refresh();
  }
}
