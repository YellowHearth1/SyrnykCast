import { api, $ } from './common.js';
import { watchTerms } from './glossary.js';

// Technical words get explanations for newcomers (В-495, В-496).
watchTerms();

/**
 * The setup wizard's link brings the one-time code in the fragment (#code=…), which the browser
 * never sends anywhere. It is filled in and removed from the address bar at once; a link opened
 * over this very page changes only the fragment, so that is watched too.
 */
function takeCode() {
  const brought = new URLSearchParams(location.hash.slice(1)).get('code');
  if (!brought) return;
  $('#code').value = brought;
  $('#code-help').hidden = true;
  $('#code-brought').hidden = false;
  history.replaceState(null, '', location.pathname + location.search);
  $('#name').focus();
}
takeCode();
window.addEventListener('hashchange', takeCode);

$('#setup').addEventListener('submit', async (event) => {
  event.preventDefault();
  const error = $('#error');
  error.hidden = true;
  try {
    await api('/api/v1/setup', { method: 'POST', body: { code: $('#code').value, display_name: $('#name').value, password: $('#password').value } });
    location.href = '/admin';
  } catch (failure) {
    error.textContent = failure.message;
    error.hidden = false;
  }
});
