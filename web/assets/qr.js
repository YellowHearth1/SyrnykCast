// The QR code for OBS (В-580): /qr shows the code of this site, /qr?for=donatello the code of the
// channel's Donatello page. The streamer adds the page as a browser source and sizes it there.
import { api } from './common.js';
import { qrSvg } from './qr-draw.js';

const place = document.getElementById('qr');
const which = new URLSearchParams(location.search).get('for') === 'donatello' ? 'donatello' : 'site';
const codes = await api('/api/v1/qr').catch(() => null);
const qr = codes?.[which];
if (qr) place.replaceChildren(qrSvg(qr, { label: qr.label, title: qr.url }));
else place.replaceChildren(Object.assign(document.createElement('p'), { className: 'note', textContent: 'Donatello ще не підключено: коду сторінки донатів поки немає. Підключіть його в панелі, розділ «Donatello».' }));
