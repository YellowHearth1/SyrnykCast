// Ready-made requests for any AI assistant. They explain the project and ask for plain language.
const INTRO = `Ти допомагаєш людині без досвіду адміністрування налаштувати SyrnykCast: власний сервер прямих трансляцій для Linux.
Як він влаштований: Rust-сервер слухає лише 127.0.0.1, Caddy віддає сайт через HTTPS (TCP 80 і 443), відео йде з OBS через WHIP і до глядачів через WebRTC по одному UDP-порту. Майстер налаштування запускається командою «syrnykcast setup», довідка лежить на сторінці /help.
Правила відповіді: пиши українською, простими словами, по одному кроку за раз. Перед кожною командою скажи, що вона робить і як її скасувати. Не проси надсилати паролі, ключі, токени, повний домен чи IP-адресу. Якщо чогось не знаєш, чесно скажи й запропонуй спосіб перевірити. Спершу запитай дистрибутив Linux, систему ініціалізації й модель роутера, якщо це важливо.`;

export const PROMPTS = [
  ['Перше налаштування', 'Проведи мене через перше налаштування SyrnykCast від самого початку. Спершу поясни, що мені потрібно мати, а що не обов\'язково.'],
  ['Домен і DNS', 'Я купую або вже маю домен. Поясни, що таке запис A, де його створити саме в моєму реєстраторі й як перевірити, що він працює.'],
  ['Роутер і порти', 'Допоможи перенаправити на роутері TCP 80, TCP 443 і мій UDP-порт відео на цей комп\'ютер. Спитай модель роутера й підкажи, де шукати потрібний розділ.'],
  ['Динамічна IP і CGNAT', 'Поясни, чи маю я статичну IP-адресу, що таке CGNAT, як це перевірити й що сказати провайдерові. Порівняй статичну IP, динамічний DNS і недорогий VPS.'],
  ['Безпека на домашньому ПК', 'Я запускаю SyrnykCast лише на своєму комп\'ютері під час етерів. Поясни ризики, що видно глядачам, і дай короткий список заходів безпеки.'],
  ['OBS і кодування', 'Допоможи налаштувати OBS для WHIP і obs-multi-rtmp. Спитай мою відеокарту й драйвер, поясни NVENC 13.0 на драйверах 580xx, бітрейт і ключові кадри.'],
  ['Вхід через сервіси', 'Покроково поясни, як створити OAuth-застосунок для вибраного мною сервісу: GitHub, GitLab, Codeberg, Forgejo, Gitea, Twitch або Fluxer, і куди вставити ключі в адмінці.'],
  ['Бот Twitch і YouTube', 'Поясни, як підключити бота до Twitch і YouTube, зробити його модератором і не вичерпати квоту YouTube.'],
];

const INTRO_EN = `You are helping a person with no administration experience to set up SyrnykCast: a self-hosted live streaming server for Linux.
How it works: a Rust server listens only on 127.0.0.1, Caddy serves the site over HTTPS (TCP 80 and 443), video comes from OBS through WHIP and goes to viewers through WebRTC over one UDP port. The setup wizard starts with the command «syrnykcast setup», and the help is on the /help page.
How to answer: write in English, in plain words, one step at a time. Before each command, say what it does and how to undo it. Do not ask me to send passwords, keys, tokens, the full domain or the IP address. If you do not know something, say so honestly and suggest a way to check. First ask for my Linux distribution, init system and router model, if they matter.`;

export const PROMPTS_EN = [
  ['First setup', 'Walk me through the first setup of SyrnykCast from the very start. First explain what I need to have and what is optional.'],
  ['Domain and DNS', 'I am buying or already have a domain. Explain what an A record is, where to create it at my registrar and how to check that it works.'],
  ['Router and ports', 'Help me forward TCP 80, TCP 443 and my UDP video port on the router to this computer. Ask for the router model and tell me where to look for the right section.'],
  ['Dynamic IP and CGNAT', 'Explain whether I have a static IP address, what CGNAT is, how to check it and what to tell my provider. Compare a static IP, dynamic DNS and an inexpensive VPS.'],
  ['Security on a home PC', 'I run SyrnykCast only on my own computer during streams. Explain the risks, what viewers can see, and give a short list of security measures.'],
  ['OBS and encoding', 'Help me set up OBS for WHIP and obs-multi-rtmp. Ask for my graphics card and driver, and explain NVENC 13.0 on 580xx drivers, bitrate and keyframes.'],
  ['Sign-in through services', 'Explain step by step how to create an OAuth app for the service I choose: GitHub, GitLab, Codeberg, Forgejo, Gitea, Twitch or Fluxer, and where to paste the keys in the owner\'s panel.'],
  ['Twitch and YouTube bot', 'Explain how to connect a bot to Twitch and YouTube, make it a moderator and not run out of the YouTube quota.'],
];

/** A request in the page's language: Ukrainian, or English for every other language. */
export const buildPrompt = (task, english = false) => (english ? `${INTRO_EN}\n\nMy question: ${task}` : `${INTRO}\n\nМоє питання: ${task}`);

