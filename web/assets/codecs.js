// Which of the broadcast's qualities this browser plays over WebRTC (В-498…В-500), for every page with
// the live player.

/** H.264 profiles from the lightest; a decoder of one plays the lighter ones too. */
const H264_PROFILES = ['baseline', 'main', 'extended', 'high'];
const PROFILE_IDS = { 42: 'baseline', '4d': 'main', 58: 'extended', 64: 'high' };

/** Codecs this browser receives over WebRTC, and the strongest H.264 profile it takes. */
const receivable = (() => {
  const codecs = globalThis.RTCRtpReceiver?.getCapabilities?.('video')?.codecs || [];
  const names = new Set();
  let profile = -1;
  for (const codec of codecs) {
    const name = codec.mimeType.split('/')[1]?.toLowerCase();
    names.add(name);
    const id = /profile-level-id=([0-9a-f]{2})/i.exec(codec.sdpFmtpLine || '')?.[1]?.toLowerCase();
    if (name === 'h264' && PROFILE_IDS[id]) profile = Math.max(profile, H264_PROFILES.indexOf(PROFILE_IDS[id]));
  }
  return { names, profile };
})();

/**
 * Whether this browser plays a quality: its codec and, for H.264, its profile. Unknown means yes. No
 * browser plays B-frames smoothly over WebRTC.
 */
function playable(layer) {
  if (layer.b_frames) return false;
  if (!layer.codec || !receivable.names.size) return true;
  if (!receivable.names.has(layer.codec)) return false;
  if (layer.codec !== 'h264' || !layer.profile || receivable.profile < 0) return true;
  return H264_PROFILES.indexOf(layer.profile) <= receivable.profile;
}

/** «AV1», «HEVC», «H.264 High». */
export function codecLabel(layer) {
  const names = { h264: 'H.264', h265: 'HEVC', h266: 'VVC', vp8: 'VP8', vp9: 'VP9', av1: 'AV1' };
  const name = names[layer?.codec] || layer?.codec || '?';
  return layer?.profile && layer.profile !== 'baseline' ? `${name} ${layer.profile[0].toUpperCase()}${layer.profile.slice(1)}` : name;
}

/**
 * The qualities of the broadcast that this browser plays, strongest first, and whether all tell their
 * picture height. When there are some and it plays none, `reason` says why (`Player.setUnplayable`);
 * `jerky` in it means B-frames.
 */
export function playableLayers(status) {
  const offered = status.live ? status.layers || [] : [];
  const layers = offered.filter(playable);
  const unplayable = offered.length && !layers.length ? offered[0] : null;
  const lacking = unplayable?.codec === 'h264' && !receivable.names.has('h264');
  const reason = unplayable && { codec: codecLabel(unplayable), lacking, ...(unplayable.b_frames && !lacking && { jerky: true }) };
  return { layers, sized: layers.length > 0 && layers.every((layer) => layer.height > 0), reason };
}
