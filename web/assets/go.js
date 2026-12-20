// The big warning in front of an outside link (В-712, В-735). The page itself works without
// scripts; this adds the box «Довіряти … і відкривати його посилання одразу», which needs the
// browser's storage, opens a domain the person already trusts at once, and lets «Скасувати»
// close a tab the link opened. It also applies the site's refusal of a muscovite interface, as
// every page does.
import { guardRegion, russianInterface } from './region-gate.js';
import { canRemember, isTrusted, trustDomain } from './trusted-domains.js';

guardRegion();

const open = document.getElementById('go-open');
const box = document.getElementById('go-trust');
if (open && box && !russianInterface()) {
  const host = open.dataset.host || '';
  if (isTrusted(host)) {
    // The person trusts this domain: the warning is not shown, and the page leaves once its own
    // fonts are in, so no download is cut off half-way.
    document.body.classList.add('go-leaving');
    document.fonts.ready.then(() => location.replace(open.href));
  } else if (canRemember()) {
    box.closest('label').hidden = false;
    open.addEventListener('click', () => {
      if (box.checked) trustDomain(host);
    });
  }
}

document.getElementById('go-cancel')?.addEventListener('click', (event) => {
  if (history.length > 1) {
    event.preventDefault();
    history.back();
    return;
  }
  // A tab the chat opened has no history: close it. When the browser refuses, the link leads
  // back to the stream.
  window.close();
});
