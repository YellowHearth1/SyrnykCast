// Mistakes that a syntax check misses, such as a name used before its `const` in the same
// function (a card in the panel stayed broken that way until 24.12.2026). `scripts/check.sh` runs
// ESLint with this file when ESLint is installed; nothing else needs it.
export default [{
  files: ['**/*.js', '**/*.mjs'],
  languageOptions: { ecmaVersion: 2024, sourceType: 'module' },
  rules: {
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
}];
