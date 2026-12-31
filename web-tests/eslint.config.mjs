// Mistakes that a syntax check misses, such as a name used before its `const` in the same
// function (a card in the panel stayed broken that way until 24.12.2026). `scripts/check.sh` runs
// ESLint with this file when ESLint is installed; nothing else needs it.
/** What the browser gives by name to the code of the pages. A name missing here is a mistake or a new one to add. */
const BROWSER = [
  'AbortController', 'AbortSignal', 'addEventListener', 'atob', 'Audio', 'AudioContext', 'Blob', 'btoa', 'caches',
  'cancelAnimationFrame', 'clearInterval', 'clearTimeout', 'confirm', 'console', 'createImageBitmap', 'crypto',
  'CSS', 'CSSStyleSheet', 'CustomEvent', 'devicePixelRatio', 'document', 'DOMParser', 'Element', 'Event',
  'EventTarget', 'fetch', 'FontFace', 'getComputedStyle', 'getSelection', 'history', 'HTMLDetailsElement', 'Image',
  'innerHeight', 'innerWidth', 'IntersectionObserver', 'localStorage', 'location', 'matchMedia', 'MediaMetadata',
  'MediaStream', 'MutationObserver', 'navigator', 'Node', 'NodeFilter', 'Notification', 'OffscreenCanvas',
  'performance', 'prompt', 'queueMicrotask', 'requestAnimationFrame', 'Request', 'ResizeObserver', 'Response',
  'RTCPeerConnection', 'RTCRtpReceiver', 'scrollX', 'scrollY', 'self', 'sessionStorage', 'setInterval',
  'setTimeout', 'SpeechSynthesisUtterance', 'structuredClone', 'TextDecoder', 'TextEncoder', 'URL',
  'URLSearchParams', 'WebSocket', 'window', 'WritableStream',
];
/** What the tests get from Node on top of it. */
const NODE = ['Buffer', 'process', 'setImmediate'];
const readonly = (names) => Object.fromEntries(names.map((name) => [name, 'readonly']));

export default [{
  files: ['**/*.js', '**/*.mjs'],
  languageOptions: { ecmaVersion: 2024, sourceType: 'module', globals: readonly(BROWSER) },
  rules: {
    // A name that is nowhere: a leftover of code that moved to another file stops the page at once.
    'no-undef': 'error',
    // Inner functions may name what is defined later; the same scope may not.
    'no-use-before-define': ['error', { functions: false, classes: false, variables: false }],
    'no-dupe-keys': 'error',
    'no-duplicate-case': 'error',
    'no-dupe-else-if': 'error',
    'no-unreachable': 'error',
    'no-self-assign': 'error',
    'no-self-compare': 'error',
    'no-cond-assign': 'error',
    'no-const-assign': 'error',
    'no-func-assign': 'error',
    'no-import-assign': 'error',
    'no-unsafe-finally': 'error',
    'no-unsafe-negation': 'error',
    'no-unsafe-optional-chaining': 'error',
    'no-constant-binary-expression': 'error',
    'no-loss-of-precision': 'error',
    'no-compare-neg-zero': 'error',
    'use-isnan': 'error',
    'valid-typeof': 'error',
    // `replaceChildren(null)` writes the word «null» on the page; `el` and `fillBox` skip it.
    'no-restricted-syntax': ['error', ...["ConditionalExpression.arguments[alternate.raw='null']", "ConditionalExpression.arguments[consequent.raw='null']", "LogicalExpression.arguments[operator='&&']"]
      .map((slot) => ({ selector: `CallExpression[callee.property.name=/^(replaceChildren|append|prepend|after|before|replaceWith)$/] > ${slot}`, message: 'An empty slot shows as «null»: use fillBox.' }))],
  },
}, {
  files: ['web-tests/**', '**/*.test.mjs'],
  languageOptions: { globals: readonly(NODE) },
}];
