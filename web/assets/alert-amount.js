// The whole number in a donation's amount as the chat shows it, so the on-screen alert can pick a
// variation «from 100» for a support notice the same way it picks one for a big raid (В-278).
// «100 ₴», «1 000,50 грн», «$5.00», «500 бітів» give 100, 1000, 5 and 500; the currency is not
// converted, so a variation's number is in whatever currency the donation came in.

/** The whole part of the first number in `amount`; 0 when there is none. */
export function amountCount(amount) {
  if (typeof amount !== 'string') return 0;
  // Spaces inside a number group its thousands: «1 000» is one thousand.
  const joined = amount.replace(/(\d)[\s\u00a0\u202f]+(?=\d{3}(?!\d))/g, '$1');
  const found = /\d+/.exec(joined);
  if (!found) return 0;
  const value = Number(found[0]);
  return Number.isSafeInteger(value) ? Math.min(value, 1_000_000) : 0;
}
