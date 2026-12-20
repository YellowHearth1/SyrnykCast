// «Кінозал»: a viewer finds a film in Wikidata or a full-length anime
// in Kitsu — both open, without keys — and orders it for a stream, with the month's film of their
// subscription tier or with the channel's currency. Also the «Кінозал» card under the stream.
import { api, el } from './common.js';
import { t } from './i18n.js';

/** A small poster from the site's own store, or a plain placeholder when there is none. */
function poster(film, size = 'small') {
  const box = el('div', { class: `film-poster film-poster-${size}`, 'aria-hidden': 'true' });
  const image = el('img', { alt: '', loading: 'lazy', decoding: 'async', src: `/api/v1/cinema/poster/${encodeURIComponent(film.source)}/${encodeURIComponent(film.source_id)}` });
  image.addEventListener('error', () => { image.remove(); box.classList.add('no-poster'); box.textContent = [...film.title][0] || '?'; });
  box.append(image);
  return box;
}

/** «2001 · 125 хв · аніме» */
function facts(film) {
  return [film.year > 0 ? String(film.year) : '', film.minutes > 0 ? t('filmMinutes').replace('{n}', String(film.minutes)) : '', film.kind === 'anime' ? t('filmAnime') : '']
    .filter(Boolean).join(' · ');
}

function filmLine(order) {
  return el('li', { class: 'film-line' }, poster(order, 'tiny'),
    el('div', { class: 'stack-tight grow' }, el('b', { text: order.title }),
      el('span', { class: 'note', text: [facts(order), t('requestBy').replace('{name}', order.person_name)].filter(Boolean).join(' · ') })));
}

function dialogFor() {
  let dialog = document.getElementById('cinema-dialog');
  if (!dialog) {
    dialog = el('dialog', { id: 'cinema-dialog', class: 'wide', 'aria-label': t('cinemaTitle') });
    document.body.append(dialog);
  }
  return dialog;
}

/** Opens the search and order window; `board` is /api/v1/cinema. */
export function openCinema(board) {
  const dialog = dialogFor();
  const status = el('p', { class: 'note', role: 'status' });
  const show = (text, kind = 'note') => { status.className = kind; status.textContent = text; };
  const query = el('input', { type: 'search', placeholder: t('cinemaSearchHint'), autocomplete: 'off', 'aria-label': t('cinemaSearch') });
  const results = el('div', { class: 'film-results' });
  const order = async (film, button) => {
    button.disabled = true;
    try {
      await api('/api/v1/me/cinema', { method: 'POST', body: { source: film.source, id: film.source_id } });
      show(t('cinemaOrdered').replace('{title}', film.title), 'good');
    } catch (error) { show(error.message, 'err'); button.disabled = false; }
  };
  const find = async () => {
    show(t('cinemaSearching'));
    try {
      const { films } = await api(`/api/v1/cinema/search?q=${encodeURIComponent(query.value)}`);
      show(films.length ? '' : t('cinemaNothing'));
      results.replaceChildren(...films.map((film) => {
        const button = el('button', { class: 'primary', type: 'button', text: t('cinemaOrder') });
        button.addEventListener('click', () => order(film, button));
        return el('article', { class: 'film-card' }, poster(film),
          el('div', { class: 'stack-tight grow' },
            el('h3', { text: film.title }),
            film.original_title ? el('span', { class: 'note', text: film.original_title }) : null,
            el('span', { class: 'film-facts', text: facts(film) }),
            film.description ? el('p', { class: 'film-description', text: film.description }) : null,
            el('div', { class: 'row' }, button)));
      }));
    } catch (error) { show(error.message, 'err'); }
  };
  query.addEventListener('keydown', (event) => { if (event.key === 'Enter') { event.preventDefault(); find(); } });
  dialog.replaceChildren(el('div', { class: 'stack' },
    el('div', { class: 'row' }, el('h2', { class: 'grow', text: t('cinemaTitle') }), el('button', { type: 'button', text: t('close'), onclick: () => dialog.close() })),
    el('p', { class: 'note', text: board.free ? t('cinemaHowFree') : t('cinemaHow').replace('{price}', board.price) }),
    el('div', { class: 'row' }, el('div', { class: 'grow' }, query), el('button', { type: 'button', text: t('cinemaSearch'), onclick: find })),
    status, results,
    board.planned.length ? el('h3', { text: t('cinemaPlanned') }) : null,
    board.planned.length ? el('ul', { class: 'film-list' }, ...board.planned.map(filmLine)) : null,
    el('p', { class: 'note', text: t('cinemaSources') })));
  if (!dialog.open) dialog.showModal();
  query.focus();
}

/** The «Кінозал» card under the stream: the film on now and what is planned. */
export function cinemaCard(board) {
  if (!board.now && !board.planned.length) return null;
  return el('article', { class: 'panel cinema-card' },
    el('h3', { text: t('cinemaTitle') }),
    board.now ? el('div', { class: 'film-now' }, poster(board.now, 'medium'),
      el('div', { class: 'stack-tight' }, el('span', { class: 'film-now-label', text: t('cinemaNow') }),
        el('b', { class: 'film-now-title', text: board.now.title }), el('span', { class: 'note', text: facts(board.now) }),
        el('span', { class: 'note', text: t('requestBy').replace('{name}', board.now.person_name) }))) : null,
    board.planned.length ? el('h4', { text: t('cinemaPlanned') }) : null,
    board.planned.length ? el('ul', { class: 'film-list' }, ...board.planned.slice(0, 8).map(filmLine)) : null);
}
