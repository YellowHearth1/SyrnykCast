// A stand-in for the desktop app's Rust side, so `webkit-app.mjs` can try the app's own window
// (apps/syrnykcast-app/ui) in WebKitGTK without building Tauri. Only what the window asks for is
// answered; hiding follows `syrnyk_client::hidden`, whose own tests check the real rules.
(() => {
  const channels = [];
  const hidden = { channels: [], games: [], topics: [] };
  const listings = [
    { site: 'https://olena.example.ua', name: 'Олена', title: 'Будуємо ферму', game: 'Stardew Valley', live: true, viewers: 12, starts: Math.floor(Date.now() / 1000) - 3600, language: 'uk', topics: ['затишне', 'ферма'] },
    { site: 'https://taras.example.ua', name: 'Тарас', title: 'Заводи без кінця', game: 'Factorio', live: true, viewers: 5, starts: Math.floor(Date.now() / 1000) - 600, language: 'uk', topics: ['стратегії'] },
    { site: 'https://maria.example.ua', name: 'Марія', title: 'Малюю наживо', game: '', live: false, viewers: 0, language: 'en', topics: ['мистецтво', 'затишне'] },
  ];
  const normal = (kind, value) => {
    const text = String(value).trim();
    if (kind === 'channel') return text.replace(/\/+$/, '');
    if (kind === 'topic') return text.replace(/^#+/, '').trim().toLowerCase();
    return text.toLowerCase();
  };
  const list = { channel: hidden.channels, game: hidden.games, topic: hidden.topics };
  const hides = (item) => hidden.channels.includes(item.site) || (item.game && hidden.games.includes(normal('game', item.game)))
    || item.topics.some((topic) => hidden.topics.includes(normal('topic', topic)));
  const settings = () => ({ user_agent: '', custom_user_agent: '', presets: [], applies_now: true, hidden: structuredClone(hidden) });
  window.__calls = [];
  const commands = {
    system_locale: () => new URLSearchParams(location.search).get('lang') || 'uk',
    channels: () => channels,
    app_settings: settings,
    directory: () => listings.map((item) => ({ ...item, image: null, joined: 0, pubkey: '', updated: 0, followed: false, new: false, hidden: Boolean(hides(item)) })),
    set_hidden: ({ kind, value, hide }) => {
      const entry = normal(kind, value);
      if (!entry) throw new Error('Що приховати, має бути від 1 до 200 символів.');
      const entries = list[kind];
      const index = entries.indexOf(entry);
      if (hide && index < 0) entries.push(entry);
      if (!hide && index >= 0) entries.splice(index, 1);
      return settings();
    },
  };
  window.__TAURI__ = {
    core: {
      invoke: async (name, args = {}) => {
        window.__calls.push(name);
        if (!commands[name]) throw new Error(`no command ${name} in the test`);
        return commands[name](args);
      },
    },
    event: { listen: async () => () => {} },
  };
})();
