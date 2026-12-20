// The bell next to «Стежити» (requirement В-422): the browser shows a notification when the stream
// starts, even with the site closed. Only followers get it; the site sends nothing else this way.
// The notice is encrypted for this browser and passes through the browser maker's push service
// (Google, Mozilla, Apple or Microsoft), which cannot read it. Loaded once the follow button is drawn.
import { api, el, setIcon } from './common.js';
import { t, language } from './i18n.js';

/** How long to wait for the service worker before leaving the bell out. */
const WORKER_WAIT_MS = 10000;

/** Push needs a secure page, a service worker and the Push API; some browsers have none of them. */
export const pushSupported = () => window.isSecureContext && 'serviceWorker' in navigator
  && 'PushManager' in window && 'Notification' in window;

/** The site's public key from base64url to bytes, as `applicationServerKey` wants it. */
function keyBytes(text) {
  const base64 = text.replace(/-/g, '+').replace(/_/g, '/');
  const binary = atob(base64 + '='.repeat((4 - (base64.length % 4)) % 4));
  return Uint8Array.from(binary, (char) => char.charCodeAt(0));
}

/** True when the browser's subscription was made with this key (the site may have been reset). */
function madeWithKey(subscription, key) {
  const used = subscription.options?.applicationServerKey;
  if (!used) return false;
  const bytes = new Uint8Array(used);
  return bytes.length === key.length && bytes.every((byte, index) => byte === key[index]);
}

/** A short explanation over the page, for when the browser blocks notifications. */
function explain(text) {
  let dialog = document.getElementById('notify-dialog');
  if (!dialog) {
    dialog = el('dialog', { id: 'notify-dialog', 'aria-label': t('notifyOfferTitle') });
    document.body.append(dialog);
  }
  dialog.replaceChildren(el('div', { class: 'stack' }, el('p', { text }),
    el('div', { class: 'row' }, el('button', { class: 'primary', type: 'button', text: t('close'), onclick: () => dialog.close() }))));
  if (!dialog.open) dialog.showModal();
}

/**
 * Sets up the bell. Returns `null` when this browser or this site cannot send notifications;
 * otherwise `{ update(following) }`, which shows the bell to followers and turns it off for others.
 */
export async function createBell(button, label) {
  if (!pushSupported()) return null;
  const site = await api('/api/v1/push').catch(() => null);
  if (!site?.enabled) return null;
  const key = keyBytes(site.key);
  // `ready` never settles when the service worker cannot start (some private windows): give up then.
  const registration = await Promise.race([navigator.serviceWorker.ready,
    new Promise((resolve) => { setTimeout(() => resolve(null), WORKER_WAIT_MS); })]);
  if (!registration?.pushManager) return null;
  let subscription;
  try {
    subscription = await registration.pushManager.getSubscription();
  } catch {
    // The browser's push service is off or out of reach: there is nothing the bell could do.
    return null;
  }
  if (subscription && !madeWithKey(subscription, key)) {
    // Made for an older key of this site: the push service would refuse the new signature.
    await subscription.unsubscribe().catch(() => {});
    subscription = null;
  }
  let following = false;

  const draw = () => {
    const on = Boolean(subscription) && Notification.permission === 'granted';
    button.hidden = !following;
    button.setAttribute('aria-pressed', String(on));
    setIcon(button, on ? 'bell-ring' : 'bell-outline');
    label.textContent = on ? '' : t('notifyOffer');
    label.hidden = on;
    const title = on ? t('notifyOn') : t('notifyOfferTitle');
    button.title = title;
    button.setAttribute('aria-label', title);
  };

  const send = (current) => api('/api/v1/me/push', { method: 'POST', body: { ...current.toJSON(), lang: language } });

  const turnOn = async () => {
    if (Notification.permission === 'denied') { explain(t('notifyBlocked')); return; }
    const permission = await Notification.requestPermission();
    if (permission !== 'granted') {
      if (permission === 'denied') explain(t('notifyBlocked'));
      return;
    }
    const fresh = await registration.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
    try {
      await send(fresh);
      subscription = fresh;
    } catch (error) {
      // The server refused (for example notifications were just switched off): leave nothing behind.
      await fresh.unsubscribe().catch(() => {});
      explain(error.message || t('notifyFailed'));
    }
  };

  const turnOff = async () => {
    const current = subscription;
    subscription = null;
    await api('/api/v1/me/push', { method: 'DELETE', body: { endpoint: current.endpoint } }).catch(() => {});
    await current.unsubscribe().catch(() => {});
  };

  button.addEventListener('click', async () => {
    button.disabled = true;
    try {
      if (subscription) await turnOff(); else await turnOn();
    } catch {
      explain(t('notifyFailed'));
    }
    button.disabled = false;
    draw();
  });

  return {
    async update(isFollowing) {
      const stopped = following && !isFollowing;
      following = isFollowing;
      // The server forgets a person's browsers when they stop following; the browser follows suit.
      if (stopped && subscription) {
        await subscription.unsubscribe().catch(() => {});
        subscription = null;
      }
      // Keeps the server's copy fresh, for example after the site's data was restored from a backup.
      if (following && subscription && Notification.permission === 'granted') send(subscription).catch(() => {});
      draw();
    },
  };
}
