// A read that was on its way when the connections to the site died is asked again over a new one.
import assert from 'node:assert/strict';
import { test } from 'node:test';

let died = null;
globalThis.addEventListener = (name, listener) => { if (name === 'connections-died') died = listener; };
const { api, siteAnswers } = await import('../web/assets/common.js');

/** Answers `/healthz` at once; the first `lost` reads of anything else never get an answer. */
function site(lost) {
  const asked = [];
  globalThis.fetch = (path, { signal }) => {
    asked.push(path);
    if (path === '/healthz') return Promise.resolve(new Response('ok'));
    if (lost > 0) {
      lost -= 1;
      return new Promise((_, reject) => { signal.addEventListener('abort', () => reject(signal.reason)); });
    }
    return Promise.resolve(Response.json({ path }));
  };
  return asked;
}

test('a read on its way over a dead connection is asked again and its asker gets the answer', async () => {
  const asked = site(2);
  const both = Promise.all([api('/api/v1/one'), api('/api/v1/two')]);
  died();
  assert.deepEqual(await both, [{ path: '/api/v1/one' }, { path: '/api/v1/two' }]);
  // The site was asked once for both whether it is there.
  assert.deepEqual(asked, ['/api/v1/one', '/api/v1/two', '/healthz', '/api/v1/one', '/api/v1/two']);
});

test('a site that is not there is told as one, however many ask', async () => {
  let asked = 0;
  globalThis.fetch = () => { asked += 1; return Promise.reject(new TypeError('NetworkError')); };
  assert.deepEqual(await Promise.all([siteAnswers(), siteAnswers()]), [false, false]);
  assert.equal(asked, 1);
});

test('pictures on their way let their connections go and are asked for again once the site answers', async () => {
  site(0);
  const picture = (complete, attributes) => ({
    complete, attributes,
    hasAttribute: (name) => name in attributes,
    getAttribute: (name) => attributes[name],
    setAttribute: (name, value) => { attributes[name] = value; },
    removeAttribute: (name) => { delete attributes[name]; },
  });
  const [there, coming, changed] = [
    picture(true, { src: '/a.png' }), picture(false, { src: '/b.png', srcset: '/b.png 1x, /b@2x.png 2x' }), picture(false, { src: '/c.png' })];
  globalThis.document = { images: [there, coming, changed] };
  died();
  assert.deepEqual([there, coming, changed].map((one) => one.attributes), [{ src: '/a.png' }, {}, {}]);
  changed.setAttribute('src', '/d.png');
  assert.equal(await siteAnswers(), true);
  await new Promise((resolve) => { setTimeout(resolve); });
  assert.deepEqual(coming.attributes, { srcset: '/b.png 1x, /b@2x.png 2x', src: '/b.png' });
  assert.deepEqual(changed.attributes, { src: '/d.png' });
  delete globalThis.document;
});
