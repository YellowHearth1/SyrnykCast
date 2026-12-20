// Plays a recording made of parts (requirement В-708) as one video: the server cuts a broadcast
// into ordinary MP4 files of a few minutes, and this player shows one timeline across all of
// them, switches to the next part when one ends and opens the right part when the timeline is
// moved. Browsers jump inside one part at once, so jumping anywhere in five hours is fast.

/** The index of the part that holds `seconds` on the recording's timeline. */
export function partAt(parts, seconds) {
  if (!parts.length) return -1;
  const index = parts.findIndex((part) => seconds < part.end);
  return index === -1 ? parts.length - 1 : index;
}

/** «4:05», «1:02:03». */
export function clock(seconds) {
  const whole = Math.max(0, Math.floor(seconds || 0));
  const hours = Math.floor(whole / 3600);
  const minutes = Math.floor((whole % 3600) / 60);
  const rest = String(whole % 60).padStart(2, '0');
  return hours ? `${hours}:${String(minutes).padStart(2, '0')}:${rest}` : `${minutes}:${rest}`;
}

/** Drives one `<video>` through the parts of a recording. */
export class PartPlayer {
  constructor(video, onChange) {
    this.video = video;
    this.onChange = onChange;
    this.parts = [];
    this.index = -1;
    this.wanted = false;
    video.addEventListener('timeupdate', () => this.onChange());
    video.addEventListener('play', () => this.onChange());
    video.addEventListener('pause', () => this.onChange());
    video.addEventListener('ended', () => {
      if (this.index + 1 < this.parts.length) this.load(this.index + 1, 0, true);
      else { this.wanted = false; this.onChange(); }
    });
  }

  /** Length of the whole recording, in seconds. */
  get duration() {
    return this.parts.length ? this.parts[this.parts.length - 1].end : 0;
  }

  /** Where the recording is now, in seconds. */
  get time() {
    const part = this.parts[this.index];
    return part ? part.start + (this.video.currentTime || 0) : 0;
  }

  get playing() {
    return this.wanted;
  }

  /** Opens a recording at its start. */
  open(id, parts) {
    this.id = id;
    this.parts = parts;
    this.wanted = false;
    return this.load(0, 0, false);
  }

  load(index, offset, play) {
    this.index = index;
    const video = this.video;
    return new Promise((resolve) => {
      const ready = () => {
        video.removeEventListener('loadedmetadata', ready);
        video.currentTime = Math.max(0, offset);
        if (play) video.play().catch(() => { this.wanted = false; this.onChange(); });
        this.onChange();
        resolve();
      };
      video.addEventListener('loadedmetadata', ready);
      video.src = `/api/v1/recordings/${encodeURIComponent(this.id)}/parts/${index}`;
      video.load();
    });
  }

  /** Moves to `seconds` on the recording's timeline, in another part if needed. */
  seek(seconds) {
    if (!this.parts.length) return Promise.resolve();
    const target = Math.min(Math.max(0, seconds), Math.max(0, this.duration - 0.05));
    const index = partAt(this.parts, target);
    const offset = target - this.parts[index].start;
    if (index === this.index && this.video.readyState > 0) {
      this.video.currentTime = offset;
      return Promise.resolve();
    }
    return this.load(index, offset, this.wanted);
  }

  toggle() {
    this.wanted = !this.wanted;
    if (this.wanted) this.video.play().catch(() => { this.wanted = false; this.onChange(); });
    else this.video.pause();
    this.onChange();
  }
}
