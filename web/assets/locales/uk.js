// SyrnykCast: the site's interface in Ukrainian (uk).
//
// To translate the site, copy en.js to xx.js (xx is your language's code, such as pl or de),
// translate the texts and follow docs/TRANSLATING.md. English (en.js) is the reference: every
// language has exactly its keys and its {variables}, and scripts/locales.mjs checks that.
//
// A translation into the muscovite language (ru) will never be part of an official SyrnykCast
// release: muscovy is waging a war against Ukraine, SyrnykCast refuses a muscovite interface, and a
// pull request that adds one is closed (see «Region policy» in AGENTS.md).
//
// How to read this file
// - Each line is `key: 'text',`. Translate the text only: keep the key, the quotes and the comma.
//   Text with an apostrophe (') is written in double quotes ("…").
// - Words in braces, such as {name} or {count}, are filled in by the site. Keep each one exactly as
//   it is, in Latin letters, once; move it wherever your sentence needs it. The comment above the
//   line says what it holds.
// - «Button: at most N characters»: N is the longer of the current Ukrainian and English texts, and
//   both fit on a phone. Longer text may wrap onto a second line; check it at phone width.
// - Plural forms: a word after a number has three keys, xOne, xFew and xMany. The site picks one
//   by your language's plural rules (Intl.PluralRules): «one» → xOne, «few» → xFew, any other
//   category → xMany. Ukrainian: 1, 21, 31 → One; 2–4, 22–24 → Few;
//   0, 5–20, 25–30 → Many. English: 1 → One, everything else → Many (xFew is never shown, but keep
//   it). The number itself is not part of the text.
// - Sections follow the screens. A comment «Shown in: …» lists the places of a shared string.

export default {
  // ── Shared: strings shown in several places ──
  // Shown in: «Subscribe» window, viewer page.
  // Button: at most 11 characters.
  subscribe: 'Підписатися',
  // Shown in: «Appearance» window, «Subscribe» window.
  // Button: at most 11 characters.
  copied: 'Скопійовано',
  // Shown in: account window, viewer page.
  // Button: at most 7 characters.
  signIn: 'Увійти',
  // Shown in: «Request a video» window, points menu.
  requestLink: 'Посилання на відео YouTube',
  // Shown in: «Request a video» window, points menu.
  // Button: at most 10 characters.
  requestCheck: 'Перевірити',
  // Shown in: «Request a video» window, points menu.
  requestFrom: 'Від',
  // Shown in: «Request a video» window, points menu.
  requestTo: 'До',
  // Shown in: OBS alerts, «Cinema» window, «Request a video» window.
  // {name} is who ordered it.
  requestBy: 'замовлення {name}',
  // Shown in: «Request a video» window, points menu.
  requestBadTime: 'Напишіть час як 1:30 або 1:02:03.',
  // Shown in: OBS alerts, «Cinema» window.
  cinemaNow: 'Зараз дивимось',
  // Shown in: OBS alerts, «Cinema» window.
  // {n} is the film's length in minutes.
  filmMinutes: '{n} хв',
  // Shown in: player, viewer page.
  returning: 'Зв\'язок зі стримером обірвався. Етер продовжиться сам, щойно OBS підключиться знову.',
  waiting: 'Зараз не в етері. Сторінка підключиться сама, щойно трансляція почнеться.',
  // Shown in: chat, player, points menu.
  connecting: 'Підключення…',
  messageReturned: 'Зв\'язок обірвався, і повідомлення не дійшло. Воно знову в полі: надішліть ще раз.',
  messageLost: 'Зв\'язок обірвався, і це не дійшло: {text}',
  signInToWatch: 'Цей етер бачать лише ті, хто ввійшов. Увійдіть, щоб дивитися.',
  noWebrtc: 'Цей браузер не вміє WebRTC, тож етер тут не показати. Відкрийте сторінку у Firefox, Chrome чи Safari. Записи етерів працюють і тут.',
  noDecoder: 'Браузер отримує відео, але не має чим його показати (H.264), тож іде лише звук. Firefox завантажує потрібний модуль сам за кілька хвилин після першого запуску: зачекайте й оновіть сторінку або відкрийте її в Chrome чи Safari.',
  // Shown in: the player on other sites (/embed).
  embedOpenSite: 'Дивитися на сайті каналу',
  // Shown in: player, viewer page.
  high: 'Висока',
  // Shown in: «Cinema» window, player, «Subscribe» window, viewer page.
  medium: 'Середня',
  // Shown in: player, viewer page.
  low: 'Низька',
  // Shown in: account window, chat, «Appearance» window.
  // Button: at most 9 characters.
  cancel: 'Скасувати',
  // Shown in: account window, viewer page.
  bluesky: 'Bluesky',
  // Shown in: account window, chat admission.
  // Button: at most 4 characters.
  next: 'Далі',
  // Shown in: account window, chat requests, ban evasion queue, chat admission, chat, «Cinema» window, filter queue, game card, notification bell, «My packs» window, profile, «Request a video» window, «Subscribe» window, person's card.
  // Button: at most 7 characters.
  close: 'Закрити',
  // Shown in: chat, emoji menu.
  emotes: 'Емоджі',
  // Shown in: account window, settings, name plate, name gradient, profile.
  // Button: at most 8 characters.
  save: 'Зберегти',
  // Shown in: ban evasion queue, chat.
  banEvasionQueue: 'Схоже на обхід бана',
  // Shown in: clip panel, player.
  clipTitle: 'Кліп',
  // Shown in: chat, profile.
  profileTitle: 'Профіль',
  // Shown in: profile, person's card.
  // Button: at most 12 characters.
  achievements: 'Досягнення',
  // Shown in: name plate, name gradient, profile.
  colorSquare: 'Насиченість і яскравість',
  // Shown in: name plate, name gradient, profile.
  colorHue: 'Відтінок',
  // Shown in: name plate, name gradient, profile.
  colorCode: 'Код кольору',
  // Shown in: name plate, name gradient, profile.
  saved: 'Збережено.',
  // Shown in: chat, filter queue.
  filterQueue: 'Видалено фільтром',
  // Shown in: chat admission, chat, viewer page.
  rulesTitle: 'Правила чату',
  // Shown in: emoji menu, points menu, sticker menu.
  closeMenu: 'Закрити',
  // Shown in: chat admission, chat.
  admissionRejected: 'Модератори відхилили попередню заявку. Її можна надіслати знову.',
  // Shown in: chat admission, chat.
  admissionRefused: 'Вас не допущено до чату цього каналу.',
  // Shown in: chat admission, chat.
  admissionWelcome: 'Вас допущено до чату. Можна писати!',
  // Shown in: chat requests, chat.
  admissionQueue: 'Заявки в чат',
  // Shown in: chat requests, ban evasion queue.
  admissionShowDecided: 'Показати вирішені',
  // Shown in: chat, points menu.
  // Button: at most 16 characters.
  rewards: 'Нагороди за бали',
  // Shown in: chat badges, filter queue, studio, person's card.
  platform_twitch: 'Twitch',
  // Shown in: chat badges, filter queue, studio, person's card.
  platform_youtube: 'YouTube',
  // Shown in: chat badges, filter queue, studio, person's card.
  platform_syrnykcast: 'Цей сайт',
  // Shown in: chat, person's card.
  // Button: at most 17 characters.
  userCard: 'Про людину',
  // Shown in: filter queue, person's card.
  timeoutLength: 'Тривалість таймауту',
  banDeleteAll: 'Під час бану видалити всі повідомлення людини, а не лише за останню годину',
  // Shown in: filter queue, person's card.
  for_minute: '1 хвилина',
  // Shown in: filter queue, person's card.
  for_tenMinutes: '10 хвилин',
  // Shown in: filter queue, person's card.
  for_hour: '1 година',
  // Shown in: filter queue, person's card.
  for_day: '1 доба',
  // Shown in: chat, person's card.
  moderatorDecision: 'Рішення модератора',
  // Shown in: «Appearance» window, person's card.
  done: 'виконано',
  // Shown in: filter queue, person's card.
  // Button: at most 7 characters.
  tool_timeout: 'Таймаут',
  // Shown in: filter queue, person's card.
  // Button: at most 8 characters.
  tool_ban: 'Забанити',
  // Shown in: «My packs» window, sticker menu.
  packRemoveItem: 'Прибрати',
  // Shown in: «Subscribe» window, viewer page.
  freeSiteNow: 'Сайт тепер безплатний: підписка не потрібна, усе відкрито для всіх.',
  // Shown in: chat, sticker menu.
  stickersAndMedia: 'Наліпки й медіа',
  // Shown in: chat, points menu.
  streakTitle: 'Серія переглядів',
  // Shown in: the fundraising goal block (viewer page, emoji menu, sticker menu). Its heading when the streamer gave the goal no title.
  goalTitle: 'Ціль збору',
  envelopeTitle: 'Конверт ПриватБанку',
  envelopeButton: 'Поповнити конверт',
  checkTitle: 'Перевірка доступу',
  checkIntro: 'Відкрийте цю сторінку з телефона через мобільний інтернет, вимкнувши Wi-Fi. Так видно, чи можуть до вас підключитися люди ззовні.',
  checkAgain: 'Перевірити ще раз',
  checkRunning: 'Перевіряю…',
  checkWorks: 'працює',
  checkFails: 'не працює',
  checkHttpsOk: 'Сертифікат отримано, сторінка захищена.',
  checkHttpsNo: 'Сторінка відкрита без HTTPS.',
  checkChat: 'Чат',
  checkChatOk: "З'єднання чату працює.",
  checkChatNo: 'Перевірте налаштування Caddy.',
  checkVideo: 'Порт відео',
  checkVideoNoWebrtc: 'Цей браузер не вміє WebRTC, тож порт відео тут не перевірити. Відкрийте сторінку у Firefox, Chrome чи Safari.',
  checkVideoOk: 'UDP-порт доступний ззовні.',
  checkVideoNo: 'Відкрийте UDP-порт у брандмауері та на роутері, потім запустіть майстер ще раз.',
  helpTitle: 'Довідка',
  tomatoThrow: 'Кинути помідор',
  tomatoAim: 'Торкніться відео',
  tomatoPrice: 'Один помідор: {price} з гаманця',
  tomatoFree: 'Помідори безплатні',
  tomatoFrom: 'Помідор від {name}',
  ttsViewer: 'Читати чат уголос',
  ttsViewerVolume: 'Гучність читання чату',
  ttsViewerNoVoice: 'На цьому пристрої немає голосу, що працює без інтернету',
  latestVideo: 'Останнє відео',
  latestPost: 'Останній допис',
  latestOpenPost: 'Відкрити допис',
  latestSpotify: 'Плейлист Spotify',
  latestSpotifyStart: 'Увімкнути плеєр Spotify',
  latestSpotifyNote: 'Плеєр завантажиться з Spotify, і Spotify побачить цей перегляд.',
  entryTomato: 'Помідор',
  siteQr: 'QR-код сайту',
  siteQrHint: 'Наведіть камеру телефона, щоб відкрити цей сайт.',
  qrTitle: 'QR-код',
  qrNoEnvelope: 'Конверт ПриватБанку ще не додано: коду поки немає. Додайте його в панелі, розділ «ПриватБанк».',
  qrNoDonatello: 'Donatello ще не підключено: коду сторінки донатів поки немає. Підключіть його в панелі, розділ «Donatello».',
  envelopeQr: 'QR-код для поповнення конверта з телефона',
  goalArchive: 'Попередні збори: {n}',
  goalArchiveReached: 'Досягнуто.',
  // Shown in: the fundraising goal block. {raised} is the amount raised and {target} the goal, each with the currency name, such as «500 coins».
  goalProgress: 'Зібрано {raised} з {target}',
  // Shown in: the fundraising goal block.
  goalPromise: 'Коли зберемо, наліпки й емоджі каналу стануть безплатними для всіх.',
  // Shown in: the fundraising goal block.
  goalReached: 'Ціль досягнуто: наліпки й емоджі каналу тепер безплатні для всіх.',
  // Shown in: the channel goals card on the viewer page (В-571). Its heading.
  channelGoalsTitle: 'Цілі каналу',
  // Shown in: the channel goals card, when the streamer gave a goal no title.
  channelGoalFollowers: 'Ціль: послідовники',
  channelGoalSubscribers: 'Ціль: підписники',
  // Shown in: the channel goals card. {current} counted so far, {target} the goal.
  channelGoalProgress: '{current} з {target}',
  // Shown in: the channel goals card. {left} still to go.
  channelGoalLeft: 'Залишилося: {left}',
  channelGoalReached: 'Ціль досягнуто!',

  // ── Viewer page (the site's main page, /): the player, the bar under it, the channel tabs and the «About» tab ──
  // A small label over the player: at most 6 characters.
  live: 'НАЖИВО',
  // A small label over the player: at most 10 characters.
  offline: 'НЕ В ЕТЕРІ',
  reconnecting: 'ЗВ\'ЯЗОК ОБІРВАВСЯ',
  // A word after a number that the site writes itself; most places use viewersOne/Few/Many.
  viewers: 'глядачів',
  subscribersTitle: 'Підписники каналу',
  // {tier} is the tier name the streamer chose; {months} is the number of months.
  subscriberLine: '{tier}, {months} міс.',
  // Plural forms of one word: donationsOne, donationsFew, donationsMany (see «Plural forms» at the top). The number stands before the word.
  donationsOne: 'донат',
  donationsFew: 'донати',
  donationsMany: 'донатів',
  supportTitle: 'Підтримали канал',
  supportTop: 'Найщедріші',
  supportRecent: 'Останні донати',
  // Button: at most 23 characters.
  supportButton: 'Підтримати на Donatello',
  goalDonateTo: 'Підтримати збір «{name}» на Donatello',
  jarTitle: 'Банка monobank',
  jarProgress: 'Зібрано {raised} ₴ з {goal} ₴',
  jarRaised: 'Зібрано {raised} ₴',
  jarButton: 'Поповнити банку',
  // Shown in: «Top up the jar» window.
  jarIntro: 'Виберіть, що станеться на етері, і скопіюйте коментар. Вставте його в банці: за коротким кодом сайт упізнає ваш вибір. Можна й нічого не вибирати, а просто написати кілька слів.',
  // {sum}: smallest top-up in hryvnias, such as 20.
  jarLeast: 'від {sum} ₴',
  jarSound: 'Звук',
  // Button: at most 9 characters.
  jarListen: 'Послухати',
  jarVote: 'Голос у голосуванні',
  // {time}: a time, such as 21:30.
  jarVoteUntil: 'Триває до {time}.',
  jarVideo: 'Відео з YouTube',
  jarVideoSignIn: 'Щоб вибрати відео, увійдіть на сайт: черга замовлень рахує їх за людиною.',
  // {min}, {max}: lengths, such as 0:05 and 1:00.
  jarVideoHint: 'Уривок триває від {min} до {max}. Сайт перевірить його зараз і ще раз, коли прийде донат.',
  // Button: at most 16 characters.
  jarVideoPick: 'Вибрати уривок',
  // {title}: the video. {from}, {to}: moments, such as 0:30 and 1:00. {until}: a day and a time.
  jarVideoPicked: 'Вибрано: {title}, {from}–{to}. Код діє один раз, до {until}.',
  jarVideoSound: 'Відео грає зі своїм звуком, тому вибраний звук не ввімкнеться.',
  jarWords: 'Ваші слова для сповіщення',
  // {n}: characters left, {max}: 160.
  jarLeft: 'Лишилося знаків: {n} з {max}',
  // {sum}: hryvnias.
  jarNeeded: 'Щоб вибране спрацювало, поповніть банку щонайменше на {sum} ₴.',
  // Button: at most 19 characters.
  jarCopy: 'Скопіювати коментар',
  // Button: at most 14 characters.
  jarOpen: 'Відкрити банку',
  jarNoRefund: 'Повернути гроші з банки сайт не може. Якщо код із помилкою, сума замала або відео вже не проходить перевірку, донат зарахується як звичайний.',
  // Plural forms of one word: viewersOne, viewersFew, viewersMany (see «Plural forms» at the top). The number stands before the word.
  viewersOne: 'глядач',
  viewersFew: 'глядачі',
  viewersMany: 'глядачів',
  requestButton: 'Замовити відео',
  cinemaButton: 'Кінозал',
  unmute: 'Увімкнути звук (M)',
  mute: 'Вимкнути звук (M)',
  fullscreen: 'На весь екран (F)',
  auto: 'Авто',
  audioOnly: 'Лише звук',
  mbps: 'Мбіт/с',
  kbps: 'кбіт/с',
  // {codec} is the name of the video format, such as «AV1».
  jerky: 'Етер має B-кадри, які браузери наживо показують ривками. Стример може вимкнути їх в OBS: «Вивід» → «B-кадри: 0».',
  unplayable: 'Ваш браузер не відтворює відео цього етеру ({codec}). Звук іде далі. Відкрийте сайт в іншому браузері або попросіть стримера ввімкнути якості, які робить сервер.',
  gameNow: 'Зараз грає',
  gameWhy: 'Чому?',
  chatTab: 'Чат',
  aboutTab: 'Про канал',
  // {name} is the name of the site (channel).
  aboutChannelNamed: 'Про канал {name}',
  aboutEmptyTitle: 'Розділ «Про канал» поки порожній',
  aboutEmptyHint: 'Його бачать усі глядачі під етером. Додайте короткий опис, посилання на свої сторінки, час наступного етеру й панелі: про себе, розклад, підтримку каналу. Цю підказку бачите лише ви.',
  // Button: at most 21 characters.
  aboutFill: 'Заповнити «Про канал»',
  loginFailed: 'Не вдалося увійти. Спробуйте ще раз.',
  loginTaken: "Цей акаунт уже прив'язано до іншої особи.",
  loginBanned: 'Вхід заборонено: ця пошта належить забаненому акаунту. Якщо це помилка, напишіть власнику сайту.',
  loginOwner: 'Власник входить лише за паролем.',
  nextStream: 'Наступний етер',
  // Link: adds the announced stream to the viewer's calendar.
  toCalendar: 'У календар',
  recordingsLink: 'Записи етерів',
  chatTitle: 'Чат трансляції',
  collapseChat: 'Згорнути чат',
  expandChat: 'Показати чат',
  theatre: 'Режим кінотеатру (Alt+T)',
  // Button: at most 10 characters.
  share: 'Поділитися',
  linkCopied: 'Посилання скопійовано',
  uptime: 'Тривалість етеру',
  // Button: at most 10 characters.
  lookButton: 'Вигляд',
  supportUkraineTitle: 'Підтримайте оборону України',
  supportUkraineText: 'Україна захищається від повномасштабного вторгнення московії. Кожен внесок у перевірені фонди допомагає.',
  // Button: at most 7 characters.
  follow: 'Стежити',
  following: 'Ви стежите',
  followers: 'Послідовники',
  followSignIn: 'Увійдіть, щоб стежити за каналом',

  // ── Player messages on the viewer page ──
  buffer: 'буфер',

  // ── Player buttons: picture in picture and listening with the screen off ──
  pictureInPicture: 'Картинка в картинці',

  // ── Player: going back in a live stream ──
  rewindBack: 'Назад на 10 с (J)',
  rewindSeek: 'Перемотування етеру',
  // Button: at most 6 characters.
  fallbackNote: "Пряме з'єднання з етером не вдалося, тож відео йде запасним шляхом через сайт, на кілька секунд пізніше.",
  fallbackUnplayable: 'Прямий етер іде у форматі {codec}, якого цей браузер наживо не показує, тож відео йде запасним шляхом, на кілька секунд пізніше.',
  fallbackJerky: 'Етер має B-кадри, які браузери наживо показують ривками, тож відео йде запасним шляхом, на кілька секунд пізніше.',
  fallbackNoDecoder: 'Браузер не має чим показати прямий етер (H.264), тож відео йде запасним шляхом, на кілька секунд пізніше. Firefox завантажить потрібний модуль сам: оновіть сторінку за кілька хвилин.',
  fallbackQuality: 'Запасний шлях: {h}p',
  fallbackQualityUnknown: 'Запасний шлях',
  rewindLive: 'Наживо',
  rewindPlay: 'Грати (K)',
  rewindPause: 'Пауза (K)',
  // {h} is the picture height in pixels, such as «720».
  rewindQuality: 'Запис: {h}p',
  rewindQualityUnknown: 'Запис',
  rewindOff: "Перемотування назад з'являється, коли власник сайту вмикає «Записи етерів» або «Останні хвилини в пам'яті» (адмінка → вкладка «Етер»).",
  rewindWaiting: "Запис цього етеру ще не почався. Перемотування з'явиться за кілька секунд.",
  rewindStopped: 'Запис етеру зупинився, тому перемотати назад зараз не можна. Причину власник сайту бачить в адмінці: вкладка «Етер» → «Записи етерів».',
  rewindUnsupported: 'Цей браузер не відтворює останні хвилини запису. Перемотайте далі назад або оновіть браузер.',
  upscaleOn: 'Чіткіше збільшення: увімкнено',
  upscaleOff: 'Чіткіше збільшення: вимкнено',
  upscaleNote: 'Запис збільшується до розміру екрана з підвищенням різкості на відеокарті вашого пристрою (підхід AMD FSR 1). Справжніх деталей це не додає: їх немає в записі.',

  // ── Player: the clip panel (a clip of the moment the viewer went back to) ──
  // {n} is a number of seconds.
  clipSeconds: '{n} с',
  clipMinutes: '{n} хв',
  clipLength: 'Тривалість',
  clipQuality: 'Якість',
  clipQualityOnly: 'Якість (як у записі)',
  // {h} is the picture height in pixels.
  clipAsRecorded: 'Як у записі ({h}p)',
  clipAsRecordedUnknown: 'Як у записі',
  // {h} is the picture height in pixels.
  clipUpscale: 'Збільшити до {h}p',
  clipUpscaleNote: "Збільшений кліп виглядає чіткіше за звичайне збільшення, але справжніх деталей у ньому не з'являється: їх немає в записі. Готується довше, до хвилини.",
  // {from} is the start in the recording (m:ss); {to} is the end in the recording (m:ss).
  clipRange: 'Від {from} до {to}',
  // Button: at most 13 characters.
  clipSave: 'Зберегти кліп',
  // Button: at most 7 characters.
  clipClose: 'Закрити',
  clipMaking: 'Готуємо кліп…',
  // {mb} is the file size in megabytes, such as «12.5».
  clipReady: 'Кліп готовий ({mb} МБ).',
  clipDownloadAgain: 'Завантажити ще раз',
  clipDownload: 'Завантажити',
  chatClipMaking: 'Готуємо кліп за останні {n} с. Його бачите лише ви.',
  clipSignIn: 'Щоб зберегти кліп, увійдіть на сайт.',
  clipBusy: 'Ваш попередній кліп ще готується, або сервер саме готує кілька кліпів. Спробуйте за хвилину.',
  clipGone: 'Запису цього етеру вже немає.',
  clipFailed: 'Кліп не вдалося зробити.',
  clipShareTitle: 'Назва кліпу',
  // The title the clip gets unless the viewer writes another.
  clipTitleDefault: 'Кліп з етеру',
  // Button: at most 15 characters.
  clipShare: 'Показати в чаті',
  clipShared: 'Кліп показано в чаті сайту.',
  clipShareGone: 'Цей кліп уже в чаті, або його час минув: зробіть кліп ще раз.',
  clipShareFailed: 'Кліп не вдалося показати в чаті.',

  // ── Viewer page: the card of the game being played ──
  aboutGame: 'Про гру',
  gameLoading: 'Завантажую дані про гру…',
  gameLoadFailed: 'Не вдалося отримати дані про гру.',
  gameAlertHostile: 'Не купуйте цю гру',
  gameAlertNotRecommended: 'Цю гру не радять',
  gameAlertTranslation: 'Переклад зроблено з московської',
  gameAlertQuestion: 'Є застереження',
  gameNoEndorsement: 'Те, що гру показують в етері, не означає, що її варто купувати.',
  gameWhere: 'Де знайти гру',
  gameDataFrom: 'Дані',
  gameAddedByStreamer: 'Дані додав стример',
  gameMore: 'Докладніше',
  gameUnchecked: 'Каталог ігор зараз недоступний, тому цю гру ще не перевірено.',

  // ── Viewer page: the bell next to «Follow» (browser notifications when the stream starts) ──
  // Button: at most 9 characters.
  notifyOffer: 'Сповіщати',
  notifyOfferTitle: 'Сповіщати, коли почнеться етер',
  notifyOn: 'Сповіщення про етер увімкнено. Натисніть, щоб вимкнути',
  notifyBlocked: 'Браузер заборонив сповіщення для цього сайту. Дозвольте їх (значок біля адреси сайту → «Сповіщення») і натисніть дзвоник ще раз.',
  notifyFailed: 'Не вдалося ввімкнути сповіщення. У приватному вікні браузер їх не дає; у звичайному спробуйте ще раз пізніше.',

  // ── Viewer page, «About» tab: viewer ratings ──
  ratingsTitle: 'Рейтинги',
  ratingsEmpty: 'За цей час у рейтингах ще нікого.',
  ratingsNote: 'Лише люди, що ввійшли на сайт. Сховатися від рейтингів: «Мій акаунт».',
  ratingChatters: 'Найбільше писали в чаті',
  ratingGifters: 'Подарували найбільше підписок',
  ratingSubscribers: 'Підписані найдовше',
  ratingWatchers: 'Найбільше годин перегляду',
  ratingStreaks: 'Найдовші серії переглядів',
  ratingClippers: 'Залишили найбільше кліпів',
  // {n} is a number of months.
  ratingMonths: '{n} міс.',
  // {n} is a number of hours.
  ratingHours: '{n} год',
  ratingPeriod_week: 'Тиждень',
  ratingPeriod_month: '30 днів',
  ratingPeriod_all: 'Увесь час',

  // ── Viewer page: the sign-in window and the account window ──
  // Button: at most 8 characters.
  signOut: 'Вийти',
  onlyThisBrowser: 'Ви ввійшли лише в цьому браузері.',
  otherSignIns: 'Інші браузери, де ви ввійшли: {count}. Останній такий вхід: {time}.',
  endOtherSignIns: 'Вийти на всіх інших пристроях',
  otherSignInsEnded: 'Готово. Тепер ви ввійшли лише в цьому браузері.',
  studio: 'Студія',
  settings: 'Налаштування',
  chooseLogin: 'Вхід на сайт',
  profileLogin: 'Вхід через профіль',
  fediverse: 'Fediverse',
  peertube: 'PeerTube',
  forgejo: 'Forgejo',
  gitea: 'Gitea',
  domain: 'Власний домен',
  account: 'Ваш акаунт',
  accountHint: 'Наприклад olena@social.example.ua',
  blueskyHint: 'Наприклад olena.bsky.social',
  forgejoHint: 'Наприклад olena@codeberg.org',
  giteaHint: 'Наприклад olena@gitea.com',
  anyServer: "Підходить будь-який сервер: впишіть своє ім'я та адресу сервера через @.",
  domainHint: 'Наприклад olena.example.ua',
  // Button: at most 10 characters.
  check: 'Перевірити',
  // Button: at most 13 characters.
  ownerLogin: 'Вхід власника',
  password: 'Пароль',
  authCode: 'Код із застосунку або код відновлення',
  proofHelp: 'Додайте цей код в опис свого профілю, збережіть і натисніть «Перевірити». Потім код можна видалити.',
  newName: "Нове ім'я",
  nameTaken: "Це або дуже схоже ім'я вже зайнято.",
  nameTakenFree: 'Вільні:',
  nameTakenHint: "Дефіс, підкреслення чи схожа літера ім'я не відрізняють, а цифра 2, 8 чи 9 — відрізняє.",
  proofDomain: 'Створіть на своєму домені файл /.well-known/syrnykcast-proof із цим кодом і натисніть «Перевірити».',
  myAccount: 'Мій акаунт',
  linked: "Прив'язані акаунти",
  // Button: at most 16 characters.
  useAvatar: 'Аватарка звідси',
  // Button: at most 12 characters.
  noAvatar: 'Без аватарки',
  // Button: at most 10 characters.
  unlink: "Відв'язати",
  // Button: at most 18 characters.
  addAccount: "Прив'язати ще один",
  chatLinkTitle: 'Чат Twitch і YouTube',
  chatLinkHint: "Пишете в чаті Twitch чи YouTube з акаунта, яким не входите сюди? Прив'яжіть його кодом, і ваші повідомлення там матимуть ваш профіль: значки, колір імені й налаштування.",
  chatLinkButton: "Прив'язати чат",
  chatLinkCode: 'Напишіть у чаті Twitch чи YouTube під час етеру: {command}. Код діє {minutes} хв і спрацює один раз.',
  chatLinked: "{platform}: прив'язано акаунтів — {count}",
  privacyLink: 'Що сайт знає про вас і чому не зберігає вашу IP-адресу',
  hideFromRatings: 'Не показувати мене в рейтингах',
  deleteAccount: 'Видалити обліковий запис',
  deleteAccountNote: 'Назавжди зникнуть профіль, прив’язані акаунти, повідомлення, кліпи, наліпки, бали, гривні в гаманці й оплачена підписка. Повернути їх не можна. Спершу можна завантажити свої дані файлом. У резервних копіях сайту запис лишається, доки вони не видаляться.',
  deleteAccountName: 'Щоб підтвердити, впишіть своє ім’я: {name}',
  deleteAccountButton: 'Видалити назавжди',
  deleteAccountConfirm: 'Видалити обліковий запис назавжди?',
  myDataDownload: 'Завантажити мої дані',
  myDataNote: 'Файл JSON з усім, що сайт зберігає про вас: профіль, повідомлення, гаманець, підписки, наліпки й кліпи. Паролів і сеансів входу в ньому немає.',

  // ── Account window and a person's profile: achievements and the chat look ──
  earnedOn: 'отримано',
  // Button: at most 9 characters.
  takeBack: 'Забрати',
  // Button: at most 16 characters.
  giveAchievement: 'Дати досягнення',
  joined: 'На сайті з',
  messagesCount: 'Повідомлень',
  hoursOnStream: 'Годин на етерах',
  noAchievements: 'Досягнень ще немає.',
  chatLook: 'Мій вигляд у чаті',
  // {n} is the largest number of achievements shown.
  chatLookHint: 'Виберіть до {n} досягнень, які стоятимуть біля вашого імені, і колір імені. Якщо колір погано видно на чиїйсь темі, сайт трохи змінить його для читабельності.',
  ownNameColor: 'Свій колір імені',
  earlierNames: 'Раніше',
  until: 'до',

  // ── Profile: the subscriber's name gradient ──
  nameStyleTitle: 'Градієнт імені',
  nameFontTitle: 'Шрифт імені',
  nameFontHint: "Для передплатників каналу: ім'я своїм шрифтом, однаковим для всіх у чаті, щоб вас упізнавали за ним. Повідомлення лишаються шрифтом сайту. Видно, поки діє підписка.",
  nameFontNone: 'Шрифт сайту',
  nameFontRemoved: "Ім'я знову шрифтом сайту.",
  nameFont_caveat: 'Рукописний (Caveat)',
  nameFont_pacifico: 'Каліграфічний (Pacifico)',
  nameFont_unbounded: 'Широкий (Unbounded)',
  nameFont_jura: 'Технічний (Jura)',
  'nameFont_montserrat-alternates': 'Геометричний (Montserrat Alternates)',
  nameStyleHint: "Для передплатників каналу: ім'я переливається від 2 до 4 кольорів, а поверх можна покласти свою текстуру. Видно в чаті, поки діє підписка.",
  nameZones: 'Скільки кольорів',
  // {n} is the colour's number, 1 to 4.
  nameZone: 'Колір {n}',
  nameTexture: 'Текстура (картинка PNG, GIF, WebP чи JPEG)',
  nameTextureReady: 'Текстуру завантажено. Натисніть «Зберегти».',
  nameTextureFailed: 'Не вдалося завантажити текстуру.',
  // Button: at most 12 characters.
  nameTextureRemove: 'Без текстури',
  // Button: at most 19 characters.
  nameStyleRemove: 'Прибрати градієнт',
  nameStyleRemoved: 'Градієнт прибрано.',
  nameStyleHintFree: "Ім'я переливається від 2 до 4 кольорів, а поверх можна покласти свою текстуру. Видно в чаті.",

  // ── Profile: the plate under the name ──
  namePlateTitle: 'Плашка під іменем',
  namePlateHint: "Кольорове тло під іменем у чаті. Сайт стежить, щоб ім'я було видно: на занадто схожій плашці зберегти не вийде, а де контраст слабкий, літери отримують обведення.",
  platePresetsLight: 'Світлі кольори',
  platePresetsDark: 'Темні кольори',
  platePresetsMulti: 'Різнокольорові',
  plateCustom: 'Свій вибір',
  platePresetNote: 'Готовий набір змінює й колір імені.',
  plateShape: 'Форма',
  plateSquare: 'Квадратна',
  plateRound: 'Заокруглена',
  plateColours: 'Скільки кольорів плашки',
  // {n} is the colour's number.
  plateColour: 'Колір плашки {n}',
  plateClear: "Ім'я добре видно.",
  plateOutline: "Ім'я отримає обведення, щоб його було видно.",
  plateRefused: "На такій плашці ім'я не видно. Виберіть інший колір.",
  plateForSubscribers: 'Для передплатників',
  // Button: at most 16 characters.
  plateRemove: 'Прибрати плашку',
  plateRemoved: 'Плашку прибрано.',
  platePreviewLight: 'На світлому тлі',
  platePreviewDark: 'На темному тлі',

  // ── The «Subscribe» window: subscription tiers, the wallet and gifts ──
  subscribeTitle: 'Підписка на канал',
  // Button: at most 9 characters.
  copy: 'Копіювати',
  // Plural forms of one word: minutesOne, minutesFew, minutesMany (see «Plural forms» at the top). The number stands before the word.
  minutesOne: 'хвилина',
  minutesFew: 'хвилини',
  minutesMany: 'хвилин',
  perkStickers: 'наліпки й GIF у чаті',
  // {minutes} is minutes with their word, such as «30 minutes» (made from minutesOne/Few/Many).
  perkRequests: 'замовлення відео й музики з YouTube на етер: {minutes} на місяць',
  perkFilm: 'або один фільм на вибір замість хвилин',
  // {multiplier} is a multiplier such as «×1.5».
  perkPoints: 'бали за перегляд {multiplier}',
  perkBadge: 'значок підписника, що росте з місяцями',
  tierMine: 'Ваш рівень',
  // {tier} is the tier name; {date} is the last day of the subscription; {months} is months in total.
  subscribedLater: 'Далі вже оплачено рівень «{tier}» до {date}.',
  subscribedUntil: 'У вас «{tier}» до {date}, місяців разом: {months}.',
  fluxerTitle: 'Спільнота Fluxer',
  fluxerNote: 'Для передплатників є спільнота у Fluxer. Запрошення одноразове й діє добу.',
  fluxerInvite: 'Отримати запрошення',
  fluxerOpen: 'Відкрити запрошення',
  fluxerReady: 'Після вступу ви отримаєте роль передплатника за кілька хвилин.',
  fluxerNotLinked: 'Щоб отримати роль передплатника, увійдіть на сайт через Fluxer: інакше сайт не знає, хто ви у Fluxer.',
  fluxerJoined: 'Я вже у спільноті',
  fluxerJoinedDone: "Перевіряємо. Роль з'явиться за хвилину.",
  // {tier} is the tier name; {date} is the last day of the trial.
  trialUntil: 'У вас пробна підписка «{tier}» до {date} включно: стример подарував її, і вона закінчиться сама.',
  chooseTier: 'Рівень підписки',
  payFor: 'Скільки місяців:',
  // {n} is the number of months.
  // Button: at most 8 characters.
  monthsChoice: '{n} міс.',
  monthlyLimits: 'Хвилини замовлень і фільм даються на кожен оплачений місяць окремо: оплата наперед продовжує підписку, але не складає ліміти докупи.',
  subscribeNote: "Код пов'язує донат саме з вашим обліковим записом: ім'я в Donatello може бути будь-яким, а код ніхто не вгадає.",
  walletBalance: 'У гаманці',
  // Button: at most 7 characters.
  refreshWallet: 'Оновити',
  topUpTitle: 'Як поповнити гаманець',
  topUpStep1: 'Скопіюйте свій код:',
  topUpStep2: 'Натисніть «Відкрити Donatello», вставте код у повідомлення до донату й надішліть будь-яку суму.',
  topUpStep2Jar: 'Натисніть «Поповнити банку», вставте код у коментар і надішліть будь-яку суму в гривнях.',
  topUpJarToo: 'Або поповніть банку monobank стримера з тим самим кодом у коментарі.',
  // {rate} is what one hryvnia buys, with the currency name, such as «10 coins».
  topUpStep3: 'За кожну гривню ви отримаєте {rate}. Гаманець поповниться сам за кілька секунд, навіть коли етеру немає.',
  topUpTransfer: 'Можна й переказом: {details}. У призначенні платежу напишіть код {code}. Такий переказ стример зараховує вручну, тож гаманець поповниться не одразу.',
  topUpStep2Transfer: 'Переказуйте за реквізитами нижче й напишіть код у призначенні платежу.',
  topUpTransferAuto: 'Переказом: {details}. У призначенні платежу напишіть код {code}: гаманець поповниться сам за кілька хвилин.',
  walletHistory: 'Історія гаманця',
  entryDonation: 'Донат',
  entrySubscription: 'Підписка',
  entryOwner: 'Від стримера',
  // {to} is the recipient's name.
  entryGift: 'Подарунок, отримувач: {to}',
  giftTitle: 'Подарувати підписку',
  // {name} is the recipient's name.
  giftNote: 'Отримувач: {name}. Місяць підписки оплачується з вашого гаманця; дарувати можна лише під час етеру.',
  giftOffline: 'Подарувати підписку можна лише під час етеру.',
  // Button: at most 10 characters.
  giftButton: 'Подарувати',
  giftDone: 'Подаровано. Дякуємо.',
  // {balance} is the wallet balance with the currency name.
  giftBalance: 'У вашому гаманці: {balance}',
  perMonth: 'на місяць',
  // Button: at most 14 characters.
  onlyUpgrade: 'Лише покращити',
  // {cost} is the price with the currency name.
  toPay: 'До сплати: {cost}.',
  // {cost} is the price with the currency name.
  upgradePart: 'З них {cost} — щоб покращити вже оплачений час.',
  // Button: at most 6 characters.
  buy: 'Купити',
  bought: 'Готово, підписку оформлено.',
  // {missing} is the amount still missing, with the currency name.
  notEnough: 'Не вистачає {missing}. Поповніть гаманець донатом із кодом.',
  lowerTier: 'Нижчий за ваш рівень',
  extendTitle: 'Продовжити чи покращити',
  tiersTitle: 'Рівні підписки',
  // Button: at most 18 characters.
  openDonatello: 'Відкрити Donatello',
  entryRequests: 'Хвилини замовлень',
  entryFilm: 'Фільм у «Кінозалі»',
  entrySticker: 'Наліпка',

  // ── The «Request a video» window: a YouTube fragment that plays on stream ──
  requestTitle: 'Замовлення відео й музики',
  requestFragmentHint: "Виберіть шматок, який хочете показати, щоб довге вступне не з'їло ваші хвилини. Час пишіть як 1:30.",
  requestOpenAt: 'Подивитися з цього моменту на YouTube',
  // Button: at most 8 characters.
  requestSend: 'Замовити',
  requestSent: 'Замовлено. Відео заграє, коли до нього дійде черга.',
  // {time} is the viewer's minutes in total (m:ss); {sub} is minutes from the subscription (m:ss); {bought} is minutes bought (m:ss).
  requestTimeLeft: 'Ваші хвилини: {time} (з підписки {sub}, докуплено {bought})',
  requestFree: 'Замовлення на цьому каналі безплатні: хвилини не рахуються.',
  requestBuyTitle: 'Докупити хвилини',
  // {minutes} is the number of minutes in one block; {price} is the price of a block; {balance} is the wallet balance.
  requestBuyNote: '{minutes} хв коштують {price}. У гаманці: {balance}.',
  // Button: at most 6 characters.
  requestBuy: 'Купити',
  requestBought: 'Хвилини додано.',
  requestBlocks: 'Блоків',
  requestQueue: 'Черга',
  requestQueueEmpty: 'Зараз нічого не грає, черга порожня.',
  requestPlaying: 'Грає',
  requestNotLive: 'Замовлення приймаються лише під час етеру.',
  // {time} is the length of the chosen fragment (m:ss).
  requestLength: 'Триватиме {time}',
  requestInstant: 'миттєво',

  // ── The «Cinema» window: ordering a film or an anime ──
  cinemaTitle: 'Кінозал',
  // Button: at most 6 characters.
  cinemaSearch: 'Шукати',
  cinemaSearchHint: 'Назва фільму чи аніме',
  cinemaSearching: 'Шукаю…',
  cinemaNothing: 'Нічого не знайшлося. Спробуйте іншу назву, наприклад англійську.',
  // Button: at most 8 characters.
  cinemaOrder: 'Замовити',
  // {title} is the film's title.
  cinemaOrdered: 'Замовлено: {title}. Стример побачить його в списку.',
  // {price} is the price of a film with the currency name.
  cinemaHow: 'Знайдіть фільм або повнометражне аніме й замовте його на етер. Фільм місяця дає третій рівень підписки, а без нього фільм коштує {price}.',
  cinemaHowFree: 'Знайдіть фільм або повнометражне аніме й замовте його на етер. Замовлення безплатні.',
  cinemaPlanned: 'Заплановано',
  cinemaSources: 'Фільми — з Wikidata, аніме — з Kitsu: відкриті бази без реєстрації. Постери є не в усіх фільмів.',
  filmAnime: 'аніме',

  // ── Chat (viewer page, studio and the separate chat page /chat): messages, the message box, moderation buttons ──
  // {months} is the number of months.
  subscriberBadge: 'Підписник, місяців: {months}',
  chat: 'Повідомлення в чат',
  signInToChat: 'Увійдіть, щоб писати',
  // Button: at most 9 characters.
  send: 'Надіслати',
  newMessages: 'Нові повідомлення',
  // Button: at most 10 characters.
  reply: 'Відповісти',
  replyingTo: 'Відповідь для',
  // Button: at most 8 characters.
  delete: 'Видалити',
  // Button: at most 14 characters.
  timeout: 'Таймаут 10 хв',
  // Button: at most 8 characters.
  ban: 'Забанити',
  banAsk: 'Забанити всюди:',
  // Button: at most 14 characters.
  allowLanguage: 'Дозволити мову',
  // Button: at most 14 characters.
  addFriend: 'До друзів',
  friendStreamer: 'Друг каналу · стример',
  friendAuthor: 'Друг каналу · автор проєкту',
  newAchievement: 'Нове досягнення',
  // Button: at most 10 characters.
  rulesAccept: 'Погоджуюся',
  chatSettings: 'Налаштування чату й вигляду',
  redeems: 'отримує',
  answersYou: 'Відповідь вам',
  // {name} is the author of the message being answered.
  replyFrom: 'Вам відповідає {name}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_subscription: 'Нова підписка: {name}{level}',
  // {count} is a number; {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_subscription_more: 'Підписка {count} міс.: {name}{level}',
  // {name} is the person's name.
  notice_gift: 'Подарована підписка: {name}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space; {to} is the recipient's name.
  notice_gift_to: '{name} дарує підписку{level}: {to}',
  // {name} is the person's name; {count} is a number.
  notice_gift_more: 'Подаровані підписки: {name}, {count}',
  // {name} is the person's name.
  notice_raid: 'Рейд: {name}',
  // {name} is the person's name; {count} is a number.
  notice_raid_more: 'Рейд: {name}, глядачів: {count}',
  // {name} is the person's name.
  notice_announcement: 'Оголошення: {name}',
  // {name} is the person's name.
  notice_support: 'Підтримка: {name}',
  // {name} is the person's name; {amount} is the amount with its currency, such as «100 UAH».
  notice_support_more: 'Підтримка: {name}, {amount}',
  notice_support_monthly: 'Щомісячна підтримка: {name}, {amount}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_membership: 'Новий учасник каналу: {name}{level}',
  // {name} is the person's name; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_milestone: 'Річниця на каналі: {name}{level}',
  // {name} is the person's name; {count} is a number; {level} is the subscription tier in brackets with a space before it, such as « (Tier 2)», or nothing; put it right after the word, without a space.
  notice_milestone_more: '{name}: {count} міс. на каналі{level}',
  // {name} is the person's name.
  notice_other: 'Подія на каналі: {name}',
  // {name} is the person's name.
  notice_follow: 'Новий послідовник: {name}. Дякуємо!',
  // {old} is the old name; {name} is the person's name.
  notice_rename: "«{old}» змінює ім'я на «{name}»",
  // {sites} is the names of the sites, separated by commas.
  commandHint: 'Команди чату: {commands}',
  commandName: "ім'я",
  linkNotPicture: 'Це посилання не стане картинкою чи GIF: чат показує картинки лише з {sites}, щоб в етер не потрапило непристойне.',
  // Button: at most 14 characters.
  addToMedia: 'Додати в медіа',
  mediaAdded: 'Додано в «Медіа»',
  // Button: at most 17 characters.
  markAiMade: 'Зроблено за допомогою ШІ',
  markDownload: 'Завантажити',
  markFreeDownload: 'Вільне до завантаження',
  saveSticker: 'Додати в обране',
  // Button in the message menu (В-772): any signed-in viewer reports the message or the sticker to the moderators.
  complain: 'Поскаржитися',
  complainAsk: 'Надіслати модераторам скаргу на повідомлення від {name}?',
  complainSent: 'Скаргу надіслано модераторам. Дякуємо.',
  stickerBanned: 'Наліпку заборонено',
  hidePackForMe: 'Приховати цей набір для мене',
  blockForMe: 'Заблокувати для себе',
  blockForMeAsk: 'Приховати всі повідомлення {name} у вашому чаті? Їх перестанете бачити лише ви; розблокувати можна в «Моєму акаунті».',
  blockedForMe: 'Ви не бачитимете повідомлень {name}.',
  blockedByMe: 'Заблоковані мною',
  blockedByMeHint: 'Їхні повідомлення приховано лише у вашому чаті в цьому браузері. Нікому про це не повідомляється.',
  unblock: 'Розблокувати',
  packHiddenForMe: 'Наліпка з набору, який ви приховали.',
  showPackAgain: 'Показати набір',
  banSticker: 'Заборонити наліпку',
  banStickerPack: 'Заборонити набір',
  ttsSkip: 'Зупинити озвучення',
  banStickerAsk: 'Чому забороняєте цю наліпку? Причину бачать лише модератори в журналі. Можна лишити порожнім.',
  banStickerPackAsk: 'Чому забороняєте весь набір? Причину бачать лише модератори в журналі. Можна лишити порожнім.',
  stickerBansTitle: 'Заборонені набори',
  stickerBansIntro: 'Наліпку чи цілий набір забороняють із повідомлення в чаті. Поки заборона діє, ці картинки не можна надіслати, додати в набір чи взяти зі спільних, а в історії замість них стоїть позначка.',
  stickerBansNone: 'Заборон немає.',
  stickerBanPack: 'Набір «{name}» ({count} шт.)',
  stickerBanOne: 'Наліпка «{name}»',
  stickerBanBy: '{actor}, {date}',
  stickerBanLift: 'Скасувати заборону',
  stickerSavedTitle: 'Додано в обране',
  // {ordinal} is the ordinal word, such as «Second» (see streakOrdinals).
  streakToast: '{ordinal} серія поспіль',
  // {points} is the points with their word.
  streakToastPoints: '+{points}',
  // {points} is the points with their word.
  streakToastMilestone: 'Віха! Разом +{points}',
  // Read aloud by screen readers on a clip card in the chat. {title} is the clip's title.
  clipPlay: 'Грати кліп «{title}»',
  // A clip card whose video was removed to make room for newer clips.
  clipCardGone: 'Цей кліп уже не зберігається на сайті.',
  // Button in the actions of a chat message with a clip, for its author: at most 15 characters.
  clipRemove: 'Видалити кліп',
  // Confirmation before the author deletes a clip. {title} is the clip's title.
  clipRemoveAsk: 'Видалити кліп «{title}» разом із повідомленням? Повернути його не вийде.',

  // ── Chat: the roles shown before a name (tooltips of the badges) ──
  badge_subscriber: 'Підписник',
  badge_vip: 'VIP',
  badge_member: 'Учасник каналу',
  badge_verified: 'Підтверджений канал',
  badge_bot: 'Бот каналу',
  badge_follower: 'Стежить за каналом',

  // ── Chat: the counter under the message box ──
  // {n} is how many characters are left.
  charsLeft: 'Лишилося знаків: {n}',
  // {n} is how many characters too many.
  charsOver: 'Зайвих знаків: {n}',
  // {max} is the largest number of characters.
  messageTooLong: 'Повідомлення задовге. Найбільше знаків: {max}.',

  // ── Chat: the emoji menu ──
  emoteSearch: 'Пошук емоджі',
  favourites: 'Улюблені',
  recent: 'Нещодавні',
  frequent: 'Часто вживані',
  menuOthers: 'Інші',
  otherEmotes: 'Інші',
  addFavourite: 'Додати в улюблені',
  removeFavourite: 'Прибрати з улюблених',
  noFavourites: 'Тут будуть ваші улюблені емоджі. Наведіть на емоджі й натисніть зірочку або клацніть правою кнопкою.',
  noEmotes: 'Нічого не знайдено.',
  emojiGroup_smileys: 'Смайлики й емоції',
  emojiGroup_people: 'Люди й тіло',
  emojiGroup_nature: 'Тварини й природа',
  emojiGroup_food: 'Їжа й напої',
  emojiGroup_travel: 'Подорожі й місця',
  emojiGroup_activities: 'Заняття',
  emojiGroup_objects: 'Предмети',
  emojiGroup_symbols: 'Символи',
  emojiGroup_flags: 'Прапори',
  emotesForSubscribers: 'Емоджі каналу — лише для передплатників. Підписка — кнопкою «Підписатися».',

  // ── Chat: the sticker and media menu ──
  // Button: at most 8 characters.
  stickers: 'Наліпки',
  stickersFree: 'Наліпки тут безплатні.',
  stickersIncluded: 'Безплатно з вашою підпискою.',
  // {cost} is the price with the currency name.
  stickerPrice: 'Одна наліпка — {cost}.',
  stickersOff: 'Наліпки на цьому каналі вимкнено.',
  stickersEmpty: 'Стример ще не додав жодної наліпки.',
  stickersLoading: 'Завантаження…',
  stickersOfChannel: 'Наліпки каналу',
  packsEmptyMenu: 'Тут ще немає наліпок. Створіть свій пакунок кнопкою нижче.',
  // Button: at most 11 characters.
  packsMine: 'Мої пакунки',
  // Button: at most 5 characters.
  media: 'Медіа',
  // {sites} is the names of the sites, separated by commas.
  mediaHint: 'Посилання на GIF, картинки й відео. Безплатно: на сайт нічого не завантажується. Картинкою стає лише посилання з безпечних сайтів: {sites}.',
  mediaPlaceholder: 'https://… посилання на GIF, картинку чи допис',
  // Button: at most 8 characters.
  mediaSave: 'Зберегти',
  mediaSaved: "Збережено. Мініатюра з'явиться за мить.",
  mediaEmpty: 'Тут поки порожньо. Вставте посилання вище або натисніть на повідомлення з посиланням у чаті й виберіть «Додати в медіа».',
  stickersSaved: 'Обране',
  stickersForSubscribers: 'Наліпки каналу — лише для передплатників. Підписка — кнопкою «Підписатися».',
  stickersFreeByGoal: 'Ціль збору досягнуто: наліпки каналу безплатні для всіх.',

  // ── The «My packs» window: a subscriber's own sticker and emoji packs ──
  packsTitle: 'Мої пакунки наліпок і емоджі',
  packsHowTo: 'Створіть пакунок і додайте картинки PNG, GIF, WebP чи JPEG. Сайт сам стисне їх без зернистості: наліпки до 512×512, емоджі до 112×112, анімація зберігається.',
  // {stickers} is stickers used; {maxStickers} is stickers allowed; {emoji} is emoji used; {maxEmoji} is emoji allowed; {used} is megabytes used; {max} is megabytes allowed.
  packsUsage: 'Наліпок {stickers} з {maxStickers} · емоджі {emoji} з {maxEmoji} · місця {used} з {max} МБ',
  packNew: 'Новий пакунок',
  packName: 'Назва пакунка',
  packNamePlaceholder: 'Наприклад, Мої котики',
  packKind: 'Що в пакунку',
  packKindStickers: 'Наліпки',
  packKindEmoji: 'Емоджі',
  // Button: at most 8 characters.
  packCreate: 'Створити',
  // Button: at most 15 characters.
  packAdd: 'Додати картинки',
  packShare: 'Ділитися з іншими передплатниками',
  packShared: 'Тепер інші передплатники бачать цей пакунок і можуть додати його собі.',
  packUnshared: 'Пакунок знову лише ваш.',
  // Button: at most 16 characters.
  packDelete: 'Прибрати пакунок',
  // {name} is the pack's name.
  packDeleteConfirm: 'Прибрати пакунок «{name}» з усіма картинками? Уже надіслані наліпки лишаться в чаті.',
  packEmpty: 'Поки порожньо.',
  packWaiting: 'чекає перевірки',
  // {n} is the number of the picture being uploaded; {total} is how many pictures there are.
  packUploading: 'Додаю {n} з {total}…',
  // {n} is how many pictures were added.
  packUploaded: 'Додано: {n}.',
  packUploadWaits: 'Частина картинок чекає перевірки власника каналу.',
  packUploadFailed: 'Не вдалося додати картинку.',
  // {n} is how many people added the pack.
  packAdds: 'Додали собі: {n}',
  packEmojiHint: 'Щоб вставити своє емоджі, напишіть у повідомленні його назву між двокрапками, наприклад :kotyk:.',
  packsAdded: 'Додані собі',
  packsCommunity: 'Пакунки інших передплатників',
  packsCommunityFree: 'Пакунки інших глядачів',
  packShareFree: 'Ділитися з іншими глядачами',
  packSharedFree: 'Тепер інші глядачі бачать цей пакунок і можуть додати його собі.',
  // Button: at most 11 characters.
  packAddToMine: 'Додати собі',
  packFreeOn: 'Тепер будь-хто може завантажити картинки цього пакунка й вільно ними користуватися.',
  packFreeOff: 'Картинки пакунка знову захищені від завантаження.',
  packDownload: 'Завантажити архів',
  // Button: at most 16 characters.
  packRemoveFromMine: 'Прибрати з меню',
  // {author} is the pack author's name.
  packBy: 'автор: {author}',
  // A pack's picture count, after the number: «1 картинка», «3 картинки», «5 картинок».
  packPicturesOne: 'картинка',
  packPicturesFew: 'картинки',
  packPicturesMany: 'картинок',
  // Button, shown after a pack was added from a chat card: at most 11 characters.
  packAddedToMine: 'Додано',
  // Button: at most 20 characters.
  packCopyLink: 'Копіювати посилання',
  packLinkCopied: 'Посилання скопійовано. У чаті під ним з’явиться картка пакунка з кнопкою «Додати собі».',
  packAddedFromLink: 'Пакунок додано. Він уже в меню наліпок.',
  packsNone: 'Поки немає.',
  // {n} is how many are saved; {max} is how many can be saved.
  savedTitle: 'Обране: {n} з {max}',
  savedHowTo: 'Натисніть на наліпку в чаті й виберіть «Додати в обране», щоб надсилати її знову.',

  // ── Chat: the channel points menu (balance, rewards, watch streaks, instant playback, bot commands) ──
  // {amount} is points for an hour of watching, with their word; {chatting} is points for an hour of watching and chatting, with their word.
  pointsPerHour: 'За годину етеру: ≈ {amount}, з повідомленнями в чаті ≈ {chatting}.',
  // {multiplier} is the viewer's multiplier, such as «×2»; {amount} is points for an hour of watching, with their word.
  pointsBoostMine: 'Ваша підписка дає {multiplier}: ≈ {amount} за годину перегляду.',
  // {multiplier} is the largest multiplier, such as «×2».
  pointsBoostBest: 'З підпискою бали набираються швидше, до {multiplier}.',
  noRewards: 'Стример ще не додав нагород.',
  rewardInput: 'Ваш текст для стримера',
  rewardPaused: 'Нагороду тимчасово призупинено.',
  redeemFor: 'Отримати за',
  signInToRedeem: 'Увійдіть, щоб отримувати нагороди',
  redeemed: 'Отримано нагороду',
  // Button: at most 12 characters.
  botCommands: 'Команди бота',
  commandsHint: "Натисніть на команду, і вона з'явиться в чаті від вашого імені, як написана вручну.",
  signInToCommand: 'Увійдіть, щоб надсилати команди.',
  forModerators: 'для модераторів',
  commandTakesText: 'далі допишіть текст',
  commandAliases: 'Ще так',
  // Plural forms of one word: streamsOne, streamsFew, streamsMany (see «Plural forms» at the top). The number stands before the word.
  streamsOne: 'етер',
  streamsFew: 'етери',
  streamsMany: 'етерів',
  // {streams} is streams with their word, such as «5 streams» (made from streamsOne/Few/Many).
  streakLine: 'Серія: {streams} поспіль',
  streakNone: 'Серії зараз немає',
  // {streams} is streams with their word (made from streamsOne/Few/Many).
  streakBest: 'Найдовша: {streams}',
  // {points} is the points with their word, such as «300 points».
  streakNext: 'Наступний етер поспіль: +{points}.',
  // {points} is the points with their word.
  streakStart: 'Бали — з другого етеру поспіль: +{points}.',
  // {streams} is the milestone, streams with their word; {points} is the bonus points with their word; {left} is streams still to go, with their word.
  streakMilestone: 'Віха — {streams} поспіль: ще +{points}. Лишилося: {left}.',
  // {need} is minutes of watching needed; {watched} is minutes already watched.
  streakWatchNow: 'Цей етер зарахується після {need} хв перегляду, переглянуто {watched} хв.',
  streakCounted: 'Цей етер уже зараховано.',
  // {need} is minutes of watching needed.
  streakKeepNext: 'Дивіться наступний етер щонайменше {need} хв, щоб продовжити серію.',
  // {need} is minutes of watching needed.
  streakStartNext: 'Дивіться етер щонайменше {need} хв, щоб почати серію.',
  streakSignIn: 'Увійдіть, щоб збирати серію переглядів: за етери поспіль нараховуються бали.',
  streakProgress: 'До віхи',
  instantTitle: 'Миттєве відтворення',
  // {price} is the price of a minute, with its word; {max} is the longest fragment (m:ss).
  instantPrompt: 'Відео чи звук з YouTube грає на етері одразу, без черги. {price} за хвилину, до {max}.',
  // {points} is the price with its word.
  instantCost: 'Коштуватиме: {points}.',
  // {points} is the price as a number.
  instantPlay: 'Відтворити за {points}',
  // {price} is the price as a number.
  instantPerMinute: '{price} за хв',
  // {title} is the video's title.
  instantDone: 'Грає на етері: «{title}»',
  instantNotLive: 'Миттєве відтворення працює лише під час етеру.',

  // ── Chat: polls and predictions above the messages ──
  pollTitle: 'Голосування',
  predictionTitle: 'Ставки',
  // Plural forms of one word: votesOne, votesFew, votesMany (see «Plural forms» at the top). The number stands before the word.
  votesOne: 'голос',
  votesFew: 'голоси',
  votesMany: 'голосів',
  // Shown after the number of votes. {n}: how many of them came with donations.
  votesDonated: 'з донатів {n}',
  // Plural forms of one word: peopleOne, peopleFew, peopleMany (see «Plural forms» at the top). The number stands before the word.
  peopleOne: 'людина',
  peopleFew: 'людини',
  peopleMany: 'людей',
  voteSignIn: 'Увійдіть, щоб голосувати чи ставити бали.',
  voteEnded: 'Голосування завершено.',
  voteLater: 'Пізніше',
  voteAnnouncePoll: 'Нове голосування: {question}',
  voteAnnouncePrediction: 'Новий прогноз: {question}',
  voteShow: 'Відкрити',
  voteEndedShort: 'завершено',
  voteFree: 'Натисніть на варіант: перший голос безплатний.',
  // {cost} is the price of one extra vote, with its word.
  voteExtra: 'Можна додати голосів, по {cost} за кожен.',
  voteDone: 'Ви проголосували.',
  voteExtraCount: 'Скільки голосів додати',
  betAmount: 'Скільки балів поставити',
  betHow: 'Введіть суму й натисніть на варіант. Бали тих, хто програє, порівну поділять переможці.',
  betMore: 'Можна додати до своєї ставки.',
  betLocked: 'Ставки прийнято, чекаємо результату.',
  betResolved: 'Результат оголошено.',
  betCanceled: 'Скасовано, бали повернуто.',
  // {amount} is the points the viewer bet; {outcome} is the outcome the viewer chose.
  betMine: 'Ваша ставка: {amount} на «{outcome}».',

  // ── Chat: getting in (the rules, the streamer's form or quiz) for a newcomer ──
  admissionTitle: 'Допуск до чату',
  // {n} is the number of this point; {total} is how many points there are.
  admissionPoint: 'Пункт {n} з {total}',
  admissionAgreePoint: 'Погоджуюся з цим пунктом',
  // Button: at most 5 characters.
  admissionBack: 'Назад',
  admissionAllPoints: 'Усі пункти правил',
  admissionAllPointsHint: 'Натисніть на пункт, щоб перечитати його.',
  // Button: at most 9 characters.
  admissionSend: 'Надіслати',
  // {list} is the numbers of the points, separated by commas.
  admissionDeclinedNote: 'Ви не погодилися з пунктами: {list}. Запит піде модераторам, і вони вирішать, чи допустити вас до чату.',
  admissionAllAgreed: 'Ви погодилися з усіма пунктами, тож писати можна буде одразу.',
  admissionFormIntro: 'Стример просить відповісти на кілька питань. Модератори прочитають анкету й вирішать, чи допустити вас до чату.',
  // Button: at most 16 characters.
  admissionSendForm: 'Надіслати анкету',
  admissionOptional: "необов'язково",
  admissionQuizIntro: 'Дайте відповідь на питання тесту, щоб писати в чат.',
  // {count} is how many mistakes are allowed.
  admissionQuizMistakes: 'Можна помилитися: {count}.',
  // Button: at most 20 characters.
  admissionCheck: 'Перевірити відповіді',
  admissionPending: 'Заявку надіслано. Модератори розглянуть її, тоді ви зможете писати. Читати чат можна й зараз.',
  // {count} is how many mistakes were made.
  admissionFailed: 'Тест не пройдено, помилок: {count}.',
  // {time} is the time of day of the next try.
  admissionRetryAt: 'Спробувати знову можна о {time}.',
  admissionRetryNow: 'Можна спробувати знову.',
  admissionLoadFailed: 'Не вдалося завантажити допуск до чату.',

  // ── Chat: a person's card (opens on a click on a name) with moderation tools ──
  ownerBadge: 'Власник каналу',
  moderatorBadge: 'Модератор',
  userHandle: "Ім'я для згадок",
  userMessages: 'Повідомлень тут',
  userPoints: 'Бали',
  userPointsAmount: 'Скільки балів',
  userPointsGive: 'Нарахувати',
  userPointsTake: 'Забрати',
  userFirstSeen: 'Уперше',
  userLastSeen: 'Востаннє',
  userProfile: 'Профіль на сайті',
  userAccounts: "Прив'язані акаунти",
  userSanctioned: 'Має покарання',
  reason: 'Причина',
  reasonHint: "Необов'язково",
  tool_unban: 'Зняти покарання',
  tool_warn: 'Попередити',
  tool_add_moderator: 'Зробити модератором',
  tool_remove_moderator: 'Забрати модератора',
  tool_add_vip: 'Зробити VIP',
  tool_remove_vip: 'Забрати VIP',
  tool_shoutout: 'Порекомендувати канал',
  tool_add_site_moderator: 'Зробити модератором сайту',
  tool_remove_site_moderator: 'Забрати модератора сайту',
  tool_add_site_vip: 'Зробити VIP сайту',
  tool_remove_site_vip: 'Забрати VIP сайту',
  blocked_no_right: 'У вас немає такого права.',
  blocked_bot_missing: 'Бота цієї платформи не підключено.',
  blocked_channel_missing: 'Спершу підключіть акаунт свого каналу.',
  blocked_relink: 'Підключіть акаунт ще раз, щоб дати новий дозвіл.',
  blocked_no_broadcast: 'Працює лише під час етеру на YouTube.',
  blocked_protected: 'Цю людину не можна чіпати.',
  blocked_no_profile: 'Людина ще не входила на сайт.',

  // ── Chat, for moderators: the «Chat requests» queue ──
  admissionQueueHint: 'Люди, які хочуть писати в чат. Прочитайте анкету або пункти, з якими людина не погодилася, і вирішіть.',
  admissionQueueEmpty: 'Нових заявок немає.',
  // Button: at most 9 characters.
  admissionAdmit: 'Допустити',
  // Button: at most 9 characters.
  admissionReject: 'Відхилити',
  admissionRejectHint: 'Людина зможе надіслати заявку знову',
  // Button: at most 12 characters.
  admissionRefuse: 'Не допускати',
  // Button: at most 19 characters.
  admissionRefuseConfirm: 'Точно не допускати?',
  // Button: at most 21 characters.
  admissionRetry: 'Дати спробувати знову',
  admissionDeclinedPoints: 'Без згоди з пунктами',
  // {count} is how many mistakes were made.
  admissionMistakes: 'Помилок у тесті: {count}',
  admission_mode_rules: 'Правила',
  admission_mode_rule_points: 'Пункти правил',
  admission_mode_form: 'Анкета',
  admission_mode_quiz: 'Тест',
  admission_status_pending: 'Чекає рішення',
  admission_status_admitted: 'Допущено',
  admission_status_rejected: 'Відхилено',
  admission_status_failed: 'Тест не пройдено',
  admission_status_refused: 'Не допущено',

  // ── Chat, for moderators: the «Removed by the filter» queue ──
  filterQueueHint: 'Повідомлення, які фільтр прибрав. Прочитайте й вирішіть: бан, таймаут, імунітет або пропустити.',
  filterQueueEmpty: 'Нових записів немає.',
  filterQueueShowDecided: 'Показати вирішені',
  filterReasonWords: 'Слова',
  filterReasonLanguage: 'Московська мова',
  // Button: at most 8 characters.
  filterImmunity: 'Імунітет',
  filterImmunityHint: 'Цей фільтр більше не чіпатиме автора.',
  filterImmune: 'має імунітет',
  // Button: at most 10 characters.
  filterDismiss: 'Пропустити',
  filterDecided: 'Вирішено',
  // Button: at most 15 characters.
  filterBanConfirm: 'Точно забанити?',
  decision_ban: 'бан',
  decision_timeout: 'таймаут',
  decision_immunity: 'імунітет',
  decision_dismiss: 'пропущено',
  decision_deleted: 'повідомлення видалено',
  filterReasonComplaint: 'Скарга',

  // ── Chat, for moderators: the «Looks like ban evasion» queue ──
  banEvasionHint: "Новий акаунт увійшов із браузера, з якого раніше входив забанений акаунт. Звичайний акаунт сайт забанив одразу, власника й модераторів — ні. Якщо це справді інша людина (наприклад, один комп'ютер на родину), розблокуйте: цю пару сайт більше не банитиме.",
  banEvasionEmpty: 'Нових збігів немає.',
  // {person} is the name of the new account; {banned} is the name of the banned account.
  banEvasionWhy: 'Акаунт «{person}» увійшов із того самого браузера, що й забанений акаунт «{banned}».',
  banEvasionBanned: 'Сайт уже забанив цей акаунт автоматично.',
  banEvasionLifted: 'Автоматичний бан знято.',
  banEvasionStaff: 'Це власник або модератор: такі акаунти не бануються автоматично, це лише сповіщення.',
  // Button: at most 12 characters.
  banEvasionKeep: 'Залишити бан',
  // Button: at most 29 characters.
  banEvasionRelease: 'Це інша людина — розблокувати',
  banEvasionReleaseHint: 'Бан знімається, і цю пару сайт більше не банитиме',
  // Button: at most 9 characters.
  banEvasionAck: 'Зрозуміло',
  banEvasionOpen: 'Чекає рішення',
  banEvasionKept: 'Бан залишено',
  banEvasionReleased: 'Розблоковано',

  // ── On-screen alerts for OBS (/alerts) ──
  alertsDemo: 'Перевірка сповіщень: так вони виглядатимуть в OBS.',

  // ── The «Appearance» window ──
  asStreamer: 'Як у стримера',

  // ── Settings and studio: «Thanks for a follow» (the bot thanks new followers) ──
  followThanksTitle: 'Подяка за фолов',
  followThanksIntro: 'Бот дякує новим фоловерам із Twitch і цього сайту в чатах Twitch і YouTube, куди ввімкнено пересилання чату. Спершу він перевіряє нік на образи, зокрема замасковані. Нік, що не пройшов перевірки, бот не пише: так платформа не забанить його обліковий запис. YouTube не повідомляє про нових підписників у чаті трансляції.',
  followThanksEnabled: 'Дякувати за фолов на Twitch і YouTube',
  followThanksTemplate: 'Подяка з ніком',
  // Keep {name} and {нік} exactly as they are: the streamer types them into the bot's message.
  followThanksTemplateHint: '{нік} або {name} — нік фоловера.',
  followThanksHidden: 'Подяка без ніка',
  followThanksHiddenHint: 'Коли нік не пройшов перевірки. Нік сюди не підставляється.',
  followThanksWave: 'Подяка кільком фоловерам одразу',
  // Keep {names} and {ніки} exactly as they are: the streamer types them into the bot's message.
  followThanksWaveHint: 'Після фолова бот чекає 5 секунд тиші (щонайдовше 20 секунд) і дякує всім, хто зафоловився за цей час, одним повідомленням. {ніки} або {names} — їхні ніки через кому. Довгий список бот ділить на кілька повідомлень.',
  followThanksOthers: 'Кінець списку замість прихованих ніків',
  // Keep {count} and {кількість} exactly as they are: the streamer types them into the bot's message.
  followThanksOthersHint: '{кількість} або {count} — скільки ніків не потрапило до списку: вони не пройшли перевірки або хвиля довша за 60 ніків.',
  // Button: at most 18 characters.
  followThanksReset: 'Скинути до типових',

  // ── Studio: «Hidden names» (follows the bot thanked without the name, and why) ──
  recentStreams: 'Нещодавні етери',
  chatSearchTitle: 'Пошук у чаті',
  chatSearchHint: 'Слово або ім’я',
  chatSearchButton: 'Знайти',
  chatSearchPerson: 'Повідомлення цієї людини',
  chatSearchOlder: 'Шукати давніше',
  chatSearchUntil: 'Переглянуто чат до {time}.',
  chatSearchEnd: 'Це все, що є в чаті.',
  chatSearchNothing: 'Нічого не знайдено.',
  chatSearchHidden: 'приховане',
  hiddenNamesTitle: 'Приховані ніки',
  hiddenNamesHint: 'Фолови, за які бот подякував без ніка. Самого ніка тут немає: у чаті ця людина під замінним іменем «глядач».',
  hiddenNameMark: 'нік приховано',
  hiddenName_racial: 'расова образа',
  hiddenName_anti_ukrainian: 'антиукраїнська образа',
  hiddenName_homophobic: 'гомофобна образа',
  hiddenName_ableist: 'образа за інвалідністю',
  hiddenName_self_harm: 'заклик до самогубства',
  hiddenName_nazi: 'нацистські слова чи числа',
  hiddenNameEmpty: 'порожній нік',
  hiddenNameChannel: 'правило каналу',

  // ── Creator's panel and the setup wizard: «Manually» panels and «Copy a description for AI» (В-757, В-758) ──
  // Button that opens the manual setup of one card or step (a disclosure). Button: at most 8 characters.
  manual: 'Вручну',
  // Heading of the panel the «Manually» button opens.
  manualTitle: 'Ручне налаштування',
  // Headings of the parts of that panel.
  manualDid: 'Що зробив легкий шлях',
  manualFiles: 'Файли',
  manualCommands: 'Команди',
  manualServices: 'Програми й служби',
  manualState: 'Стан зараз',
  manualChecks: 'Перевірки',
  manualChange: 'Змінити вручну',
  // Button next to a command or a path. Button: at most 10 characters.
  manualCopy: 'Скопіювати',
  // Labels of check results in the wizard, the panel and the AI description. At most 13 characters.
  checkOk: 'Добре',
  checkWarn: 'Увага',
  checkBad: 'Потрібна дія',
  checkNote: 'Примітка',
  // Button next to an error or a failed check; it opens the description to copy. Button: at most 26 characters.
  aiCopy: 'Скопіювати опис для ШІ',
  aiPreparing: 'Готую опис…',
  // Above the description, before it is copied.
  aiShown: 'Це весь текст, який буде скопійовано. Токени, ключі, паролі, cookie, IP-адреси й адреси пошти ваш сервер уже прибрав. Текст нікуди не надсилається: куди його вставити, вирішуєте ви.',
  // Checkbox: the site's domain is removed from the description too.
  aiHideDomain: 'Прибрати й домен сайту',
  // Button: at most 16 characters.
  aiCopyText: 'Скопіювати текст',
  aiCopyFailed: 'Браузер не дозволив скопіювати. Виділіть текст вище й натисніть Ctrl+C.',
  // {error} is the server's message.
  aiFailed: 'Сервер не зміг підготувати опис: {error}',
  // Written in the description in place of removed pieces. Keep the square brackets.
  aiHiddenSecret: '[прибрано: секрет]',
  aiHiddenAddress: '[прибрано: адреса]',
  aiHiddenEmail: '[прибрано: пошта]',
  aiHiddenDomain: '[прибрано: домен]',
  // The description for an AI assistant starts with this paragraph. The lines after it start with the labels below and a colon.
  aiIntro: 'Допоможи розібратися з проблемою мого власного сервера прямих трансляцій для Linux (його версія — у рядку «Версії» нижче): Rust-сервер за Caddy (HTTPS), відео з OBS через WHIP і до глядачів через WebRTC по одному UDP-порту. Я не адміністратор: пояснюй простими словами, по одному кроку, і перед кожною командою кажи, що вона робить і як її скасувати. Деякі значення нижче прибрано заради безпеки, не проси їх надіслати.',
  aiPlace: 'Де',
  aiDoing: 'Що я намагаюся зробити',
  aiExpected: 'Що мало б статися',
  aiHappened: 'Що відбувається натомість',
  aiChecks: 'Результати перевірок',
  aiLog: 'Уривок журналу',
  aiBrowser: 'Браузер',
  aiVersions: 'Версії',
  // The last line of the description.
  aiAsk: 'Поясни, у чому найімовірніше проблема і що зробити першим.',

  // ── Creator's panel, «Domain and network»: how viewers reach the site ──
  // Where a problem is, in the AI description. {card} is the card's title.
  netPlace: 'Панель автора → Домен і мережа → {card}',
  // Card title.
  netPathTitle: 'Як глядачі дістаються сайту',
  // The path visitors take, as chosen in the setup wizard.
  netPath_direct: "Напряму: глядачі під'єднуються до цього комп'ютера через Caddy.",
  netPath_dynamic_dns: 'Напряму, з динамічним DNS: сервер сам оновлює запис домену, коли провайдер видає нову адресу.',
  netPath_vps_relay: "Через свій VPS: глядачі під'єднуються до VPS, а він пересилає сайт і відео на цей комп'ютер тунелем WireGuard, не приховуючи адрес глядачів.",
  netPath_cloudflare_tunnel: 'Через Cloudflare Tunnel: сайт, чат і запити OBS ідуть через Cloudflare, і глядачі бачать про це примітку внизу сторінки.',
  netPathNote: 'Шлях вибирають у майстрі налаштування (картка вище). Що вибрати, коли провайдер не дає статичної адреси, пояснює посібник «Етер без статичної IP-адреси».',
  // Rows of the «Manually» panels: a label, then the value.
  netDomain: 'Домен',
  netHttpsPort: 'Порт HTTPS',
  netAppAddress: "Адреса сервера (лише на цьому комп'ютері)",
  netMediaPort: 'UDP-порт для відео',
  netDataDir: 'Тека даних',
  netState: 'Стан',
  netDetail: 'Подробиці',
  netChanged: 'Змінився',
  // {port} is the HTTPS port.
  netCaddyUp: "Caddy відповідає на порту {port} цього комп'ютера.",
  netCaddyDown: "На порту {port} цього комп'ютера ніхто не відповідає: Caddy не запущено або він слухає інший порт.",
  // {caddyfile} is the path of Caddy's settings file.
  netDirectChange: 'Щоб змінити домен чи порти, запустіть майстер налаштування знову (перша команда): він перепише налаштування й блок сайту в Caddy. Вручну: змініть base_url, bind і udp_bind у розділі [media] файлу налаштувань config.toml, потім блок сайту в {caddyfile}, і перезапустіть сервер і Caddy.',
  netDirectDoing: "Сайт має відкриватися з цього комп'ютера через Caddy.",
  netDirectExpected: 'Caddy відповідає на порту HTTPS.',
  // States of Cloudflare Tunnel's connector.
  netTunnel_no_token: 'Немає токена тунелю. Запустіть майстер налаштування й вставте команду з панелі Cloudflare.',
  netTunnel_not_installed: 'Програму cloudflared не встановлено. Встановіть пакунок: sudo pacman -S cloudflared',
  netTunnel_starting: "cloudflared запущено, з'єднання з Cloudflare ще встановлюється.",
  netTunnel_connected: "Тунель з'єднано з Cloudflare.",
  netTunnel_stopped: 'cloudflared зупинився. Сервер сам запустить його знову за кілька хвилин.',
  // {when} is a date and time.
  netSince: 'Стан змінився {when}.',
  netTunnelService: 'Service URL маршруту в Cloudflare',
  netTokenFile: 'Токен, збережений зашифрованим',
  netTunnelRuns: 'Сервер запускає цю команду й передає токен у змінній середовища TUNNEL_TOKEN:',
  // {service} is the local address Cloudflare delivers visitors to.
  netTunnelChange: 'Щоб замінити токен, запустіть майстер налаштування знову й вставте нову команду з Cloudflare. У панелі Cloudflare Service URL маршруту має бути {service}.',
  netTunnelDoing: 'Сайт має бути доступний через Cloudflare Tunnel.',
  netTunnelExpected: "Тунель з'єднано з Cloudflare.",
  // Card title.
  netDyndnsTitle: 'Динамічний DNS',
  // States of the dynamic DNS updater.
  netDyndns_no_token: 'Немає токена служби DNS. Запустіть майстер налаштування й вставте його.',
  netDyndns_waiting: 'Перша перевірка адреси ще триває.',
  netDyndns_current: 'Запис домену вказує на поточну адресу цього підключення.',
  netDyndns_no_public_address: 'Роутер отримав службову адресу провайдера (CGNAT): ззовні до нього не достукатися, хоч куди вказує запис. Допоможе Cloudflare Tunnel або свій VPS (посібник «Етер без статичної IP-адреси»).',
  netDyndns_failed: 'Не вдалося оновити запис домену.',
  // {address} is this connection's external address.
  netDyndnsAddress: 'Зовнішня адреса: {address}.',
  // {domain} is the site's domain, {minutes} a number, {when} a date and time.
  netDyndnsChecked: 'Адреса для запису A домену {domain} перевіряється раз на {minutes} хв, а після обриву інтернету одразу; остання перевірка {when}.',
  netDyndnsVideo: "Відео йде за новою адресою саме, без перезапуску сервера. Глядачі, що вже дивилися, під'єднаються знову.",
  netExternalAddress: 'Зовнішня адреса',
  netDyndnsService: 'Служба DNS',
  netDyndnsRecord: 'Запис',
  netDyndnsEvery: 'Перевірка, раз на хвилин',
  // {domain} is the site's domain.
  netDyndnsChange: 'Вручну: у панелі служби DNS вкажіть у записі A домену {domain} зовнішню адресу цього підключення, як «DNS only», без проксі. З наступної перевірки сервер знову стежитиме за ним сам.',
  netDyndnsDoing: 'Запис домену має вказувати на це підключення через динамічний DNS.',
  netDyndnsExpected: 'Запис домену вказує на поточну адресу цього підключення.',
  // Card title.
  netVpsTitle: 'Тунель до VPS',
  netVpsUp: 'Тунель WireGuard до VPS піднято.',
  netVpsDown: "Тунелю до VPS немає: глядачі не дістануться сайту. Виконайте на цьому комп'ютері команду, яку показав майстер (перша команда у «Вручну»). Вона ж ставить службу, що піднімає тунель після перезавантаження.",
  // {address} is the VPS's public address.
  netVpsAddress: 'Відео оголошено на адресі VPS {address}.',
  netVpsPorts: 'Якщо сайт не відкривається ззовні, перевірте, що на VPS виконано скрипт із майстра, а в панелі провайдера VPS відкрито TCP 80 і 443, порт відео (UDP і TCP) та UDP 51820.',
  netVpsAddressLabel: 'Адреса VPS',
  netVpsInterface: 'Інтерфейс WireGuard',
  netVpsPort: 'Порт WireGuard (UDP)',
  netVpsChange: 'Щоб перейти на інший VPS, запустіть майстер налаштування знову з його адресою: він запише нові файли й новий скрипт для VPS. Дві останні команди перевіряють тунель вручну.',
  netVpsDoing: 'Сайт має бути доступний через мій VPS тунелем WireGuard.',
  netVpsExpected: 'Тунель WireGuard до VPS піднято.',

  // ── Setup wizard (syrnykcast setup): «Manually» panels and the AI description ──
  // {step} is the step's heading.
  wizardPlace: 'Майстер налаштування (syrnykcast setup) → {step}',
  // Headings of the wizard's steps, as on the page.
  wizardStepWhere: '1. Де працюватиме сайт',
  wizardStepChecks: '2. Результат перевірки',
  wizardStepApply: '3. Застосування',
  wizardChecksDoing: 'Перевіряю налаштування в майстрі.',
  wizardChecksExpected: 'Усі перевірки пройдено.',
  // {title} is the check's title.
  wizardCheckHappened: 'Перевірка «{title}» не пройшла.',
  wizardApplyDoing: 'Застосовую налаштування Caddy й брандмауера з правами адміністратора.',
  wizardApplyExpected: 'Усі кроки виконано.',
  wizardErrorDoing: 'Користуюся майстром налаштування.',
  wizardErrorExpected: 'Майстер виконує дію.',
  wizardConfigFile: 'Файл налаштувань',
  wizardWhereChange: 'Поля вище і є ручним шляхом: майстер записує їх у файл налаштувань (перший шлях). Можна й змінити цей файл у текстовому редакторі та натиснути «Перевірити», щоб побачити результат.',
  wizardApplyChange: 'Майстер записує налаштування й мережевий план (файли вище), потім запускає команду з правами адміністратора: вона додає блок сайту в Caddy й відкриває порти в брандмауері. Вручну: перевірте файли й виконайте команду в терміналі; її вивід назве крок, що не вдався.',

  // ── Settings and studio: «Protection from a raid» (В-772) ──
  shieldTitle: 'Захист від навали',
  shieldIntro: 'Перемикачі проти навали тролів. Усі типово вимкнені, а модераторів і вас вони не зупиняють.',
  shieldStickers: 'Наліпок від однієї людини за хвилину',
  shieldStickersHint: '0 — без обмеження, найбільше 60.',
  shieldTextOnly: 'Лише текст і емоджі: наліпки вимкнено',
  shieldNewcomer: 'Поріг новачка, хвилин',
  shieldNewcomerHint: 'Стільки часу після першого входу на сайт людина пише, але не надсилає наліпок і посилань. 0 вимикає поріг, найбільше 43200 (30 днів).',
  shieldRaidOn: 'Захист від навали увімкнено',
  shieldRaidMinutes: 'Під час захисту пишуть ті, хто на сайті щонайменше, хвилин',
  shieldRaidMinutesHint: 'Типово 1440 (доба): нападники зазвичай заводять акаунти за кілька хвилин до навали. Наліпки й посилання під час захисту вимкнено для всіх.',
  // Button: at most 15 characters.
  shieldSave: 'Зберегти захист',
  shieldRaidIntro: 'Одне натискання: писати можуть лише ті, хто давно на сайті, а наліпки й посилання вимикаються. Бот повідомляє про це в чаті. Те саме натискання повертає звичайний чат.',
  // Button: at most 23 characters.
  shieldRaidStart: 'Увімкнути захист',
  // Button: at most 24 characters.
  shieldRaidStop: 'Вимкнути захист',
  // {hours} is how many hours a person must have been on the site to write.
  shieldRaidStateOn: 'Увімкнено: пишуть ті, хто на сайті щонайменше {hours} год; наліпки й посилання вимкнено.',
  shieldRaidStateOff: 'Вимкнено: чат працює, як звичайно.',

  // ── Recordings page (/recordings): the player of past streams ──
  recTitle: 'Записи етерів',
  clipsTitle: 'Кліпи',
  clipsMore: 'Показати ще',
  clipsNone: 'Кліпів ще немає. Глядачі зберігають їх із етеру чи запису кнопкою «Кліп» або командою !кліп у чаті.',
  clipsPlay: 'Відтворити кліп «{title}»',
  clipsLink: 'Кліпи',
  recBack: 'До етеру',
  recEmpty: 'Записів поки немає.',
  recFailed: 'Не вдалося завантажити записи. Оновіть сторінку.',
  recWatch: 'Дивитися',
  recPlay: 'Відтворити',
  recPause: 'Пауза',
  recMute: 'Вимкнути звук',
  recUnmute: 'Увімкнути звук',
  recFull: 'На весь екран',
  recKeys: 'Клавіші: K або пробіл грає й зупиняє, J і L або стрілки перемотують на 10 с, M вимикає звук, F відкриває на весь екран.',
  recSeek: 'Місце в записі',
  recNoParts: 'У цьому записі немає жодної готової частини.',
  recUnplayable: 'Браузер не відтворює цей запис. Спробуйте інший браузер.',
  recUntitled: 'Етер без назви',
  recUpscale: 'Чіткіше збільшення',
  recClip: 'Кліп',
  recChat: 'Чат етеру',
  recChapters: 'Розділи',
  recChaptersCopy: 'Скопіювати список',
  recChapterStart: 'Початок',
  recChapterNoGame: 'Без гри',
  recChapterMoment: 'Позначений момент',
  momentTitle: 'Розділи запису',
  momentIntro: 'Позначений момент стане розділом запису цього етеру: глядач перейде туди одним натисканням. Нова гра починає розділ сама. У чаті сайту те саме робить /marker.',
  obsTitle: 'OBS не під\'єднався',
  obsWrongKey: 'О {time} OBS або інша програма назвала неправильний ключ трансляції. Якщо це ви, скопіюйте ключ на сайті ще раз і вставте в OBS у поле «Bearer Token» без пробілів. Якщо не ви, нічого робити не треба: без правильного ключа ніхто не почне етер.',
  obsNoVideo: 'О {time} OBS під\'єднався до сайту з правильним ключем, але відео до сервера не дійшло: порт UDP {port} закритий на шляху.',
  obsNoVideoFix: 'Відкрийте UDP {port} у брандмауері сервера, а якщо сервер стоїть удома, переадресуйте цей порт на роутері. OBS на тому самому комп\'ютері чи в тій самій мережі теж шле відео на цей порт. Перевірити порт можна на сторінці /check з телефона без Wi-Fi.',
  obsNoHandshake: 'О {time} OBS під\'єднався з правильним ключем, і його дані доходять до сервера, але захищене з\'єднання не склалося.',
  obsNoHandshakeFix: 'Почніть трансляцію в OBS ще раз. Якщо не допоможе, оновіть OBS: потрібна версія 30 або новіша. Антивірус, VPN чи програма, що змінює мережеві пакети, теж може заважати: вимкніть її на час перевірки.',
  obsPlace: 'Студія, трансляція з OBS на сервер SyrnykCast по WHIP',
  obsDoing: 'запуск трансляції кнопкою «Почати трансляцію» в OBS',
  obsExpected: 'на сайті починається етер',
  momentName: 'Що сталося (можна не писати)',
  momentExample: 'Наприклад: перша перемога',
  momentMark: 'Позначити момент',
  momentMarked: 'Позначено: {time}.',
  momentMarkedAs: 'Позначено: {time}, {name}.',
  momentUndo: 'Прибрати позначку',
  momentTakenBack: 'Позначку прибрано.',
  rehearsalTitle: 'Пробний етер',
  rehearsalSign: 'ПРОБНИЙ ЕТЕР',
  rehearsalIntro: 'Перевірте картинку і звук з OBS до початку. Пробний етер бачите лише ви й редактори: сайт показує глядачам, що етеру немає, сповіщення не йдуть, нічого не записується і не передається на інші платформи.',
  rehearsalWaits: 'Увімкнено. Почніть трансляцію в OBS: її побачите лише ви й редактори. Якщо OBS не з\'явиться, пробний етер вимкнеться сам: {time}.',
  rehearsalLive: 'OBS передає, а бачите це лише ви й редактори. Коли все гаразд, відкрийте етер для всіх: зупиняти OBS не треба. Щоб закінчити без глядачів, зупиніть трансляцію в OBS.',
  rehearsalBegin: 'Увімкнути пробний етер',
  rehearsalEnd: 'Вимкнути',
  rehearsalLook: 'Показати картинку',
  rehearsalHide: 'Сховати картинку',
  rehearsalOpen: 'Почати для всіх',
  rehearsalOpenAsk: 'Почати етер для всіх? Глядачі побачать його одразу й отримають сповіщення.',
  rehearsalQuality: 'Якість картинки',
  rehearsalStrongest: 'Найкраща',
  recUpscaleNote: 'Чіткіше збільшення: менший запис збільшується до розміру екрана з підвищенням різкості на відеокарті вашого пристрою (підхід AMD FSR 1). Справжніх деталей це не додає: їх немає в записі.',

  // ── Creator's panel: «Stream recordings» card (recordings, the last minutes in memory, clips in the chat) ──
  recAdminTitle: 'Записи етерів',
  recAdminLoading: 'Завантаження…',
  recAdminIntro: "Сервер записує кожен етер, а глядачі дивляться записи пізніше на сторінці «Записи етерів» і перемотують їх. Записи лежать на диску цього комп'ютера; старі сайт прибирає сам.",
  recAdminOpen: 'Відкрити сторінку записів',
  recAdminNoFfmpeg: "Для записів потрібен FFmpeg, а його не знайдено на цьому комп'ютері. Встановіть його однією з команд і оновіть сторінку (у контейнері SyrnykCast FFmpeg уже є):",
  recAdminEnabled: 'Записувати кожен етер',
  recAdminShowChat: 'Показувати чат етеру поруч із записом',
  recAdminShowChatHint: 'Повідомлення з\'являються в ту мить запису, коли їх написали, і бачать їх усі, хто бачить запис. Видалених і прихованих там немає. Коли чат старішає за строк зберігання, він зникає й біля запису.',
  recAdminDays: 'Зберігати днів',
  recAdminDaysHint: '0 — доки вистачає місця.',
  recAdminMaxGb: 'Усі записи разом, не більше ГБ',
  recAdminMaxGbHint: 'Коли записи займуть більше, найстаріші видаляються.',
  recAdminMinFree: 'Лишати вільними на диску, ГБ',
  recAdminMinFreeHint: 'Запис і нові кліпи зупиняються, перш ніж вільного місця стане менше; етер триває.',
  recAdminQuality: 'Якість запису',
  recAdminVideo: 'Відео',
  recAdminCopyVideo: 'Як в етері, без перекодування (найкраща якість, процесор не навантажується)',
  recAdminHeight: 'Роздільна здатність',
  recAdminHeightSame: 'Як в етері',
  recAdminFps: 'Кадрів за секунду',
  recAdminFpsSame: 'Як в етері',
  recAdminVideoKbps: 'Бітрейт відео, кбіт/с',
  recAdminVideoKbpsHint: 'Більше — краща картинка й більші файли.',
  recAdminAudio: 'Звук',
  recAdminCopyAudio: 'Як в етері, без перекодування (Opus)',
  recAdminAudioKbps: 'Бітрейт звуку, кбіт/с',
  recAdminAudioNote: 'Звук не стане якіснішим за той, що надсилає OBS: 320 кбіт/с має сенс, лише якщо OBS надсилає звук такої ж якості.',
  recAdminCpuNote: "Перекодування на процесорі бере до двох ядер. Якщо комп'ютер не встигає, у записі будуть пропуски, а етер не постраждає.",
  recAdminH265Note: "H.265 займає менше місця, але Firefox відтворює його не на всіх комп'ютерах.",
  recAdminAv1Note: 'AV1 дає найменші файли й відтворюється в сучасних браузерах, але на процесорі кодується повільно.',
  recAdminCpu: 'процесор',
  recAdminNvidia: 'відеокарта NVIDIA',
  recAdminIntel: 'Intel Quick Sync',
  recAdminVaapi: 'відеокарта через VA-API (AMD, Intel)',
  recAdminSave: 'Зберегти',
  recAdminSaved: 'Збережено.',
  recAdminBuffer: "Останні хвилини в пам'яті",
  recAdminBufferOff: 'Вимкнено',
  // {n} is a number of minutes, such as «1,5».
  recAdminBufferMinutes: '{n} хв',
  recAdminBufferHint: "Сервер тримає останні хвилини етеру в оперативній пам'яті в повній якості етеру, без перекодування й без запису на диск. З них глядачі роблять кліпи й перемотують етер назад навіть без записів, а з записами ці хвилини грають у повній якості.",
  // {kbps} is a bitrate with its unit, such as «6 Mbit/s».
  // {mb} is a number of megabytes.
  recAdminBufferMemory: "Займе ≈ {mb} МБ оперативної пам'яті ({kbps}).",
  // {mb} is a number of megabytes.
  recAdminBufferMemoryTypical: "Займе ≈ {mb} МБ оперативної пам'яті для типового етеру 6 Мбіт/с; точніша оцінка з'явиться під час етеру.",
  // {height} is the picture height in pixels, such as 1080.
  // {mb} is a number of megabytes.
  // {seconds} is a number of seconds.
  recAdminBufferHeld: "Зараз у пам'яті {seconds} с етеру ({height}p), {mb} МБ.",
  // {words} is FFmpeg's own message, in English.
  recAdminBufferProblem: 'Буфер останніх хвилин не працює. Причина від FFmpeg: {words}',
  recAdminClipsTitle: 'Кліпи в чаті',
  // {count} is a number of clips.
  // {gb} is a number of gigabytes.
  recAdminClipsNow: 'Зараз у чаті кліпів: {count}, разом {gb} ГБ.',
  recAdminClipsGb: 'Усі кліпи в чаті разом, не більше ГБ',
  recAdminClipsGbHint: 'Коли кліпи займуть більше, найстаріші видаляються, а їхні картки в чаті кажуть, що кліпу вже немає.',
  recAdminClipsPerDay: 'Кліпів у чаті від однієї людини за добу',
  recAdminClipsPerDayHint: '0 — без обмеження. Модератори й ви не обмежені.',
  recAdminClipLength: 'Найдовший кліп',
  recAdminClipLengthHint: 'Глядачі вибирають довжину кліпу до цієї межі. Кліп довший за хвилину не можна збільшити до вищої якості: це надовго зайняло б процесор. Команда !кліп у чаті Twitch робить кліпи до хвилини.',
  // {gb} is a number of gigabytes.
  // {kbps} is a bitrate with its unit, such as «6 Mbit/s».
  recAdminHour: 'Година запису ≈ {gb} ГБ ({kbps}).',
  recAdminHourCopy: "Запис зберігає етер як є, тож займає стільки, скільки надсилає OBS. Оцінка з'явиться під час етеру; типовий 1080p60 (6 Мбіт/с) — близько 2,8 ГБ за годину.",
  // {count} is a number of recordings.
  // {free} is a number of gigabytes.
  // {used} is a number of gigabytes.
  recAdminRoom: 'Вільно на диску: {free} ГБ. Записи займають {used} ГБ ({count}).',
  // {hours} is a number of hours.
  recAdminFits: 'Місця вистачить приблизно на {hours} год запису.',
  // {size} is the picture size, such as «1920×1080».
  recAdminRecording: 'Іде запис ({size}).',
  recAdminWaiting: 'Запис почнеться з наступним етером.',
  recAdminOff: 'Записи вимкнено.',
  // {count} is a number of gaps.
  recAdminSkipped: "Комп'ютер не встигав записувати: пропусків — {count}.",
  recAdminStoppedFreeSpace: 'Запис зупинено: вільного місця на диску менше, ніж ви вказали. Видаліть непотрібні записи або зменште нижню межу.',
  recAdminStoppedSpaceUsed: 'Запис зупинено: записи зайняли все місце, яке ви їм дали. Збільште межу або зніміть «Зберегти» зі старих записів.',
  recAdminStoppedNotH264: 'Запис зупинено: OBS надсилає відео не в H.264, а запис приймає лише H.264 (навіть коли перекодовує). Виберіть в OBS кодувальник H.264 (x264, NVENC H.264 чи інший H.264).',
  recAdminStoppedNoFfmpeg: 'Запис не почався: FFmpeg не запустився.',
  recAdminStoppedFailed: "FFmpeg зупинився під час запису. Найчастіше вибраний кодувальник відеокарти не працює на цьому комп'ютері: виберіть процесор або «Як в етері». Слова FFmpeg:",
  recAdminList: 'Записи',
  recAdminEmpty: 'Записів поки немає.',
  recAdminKeep: 'Зберегти назавжди',
  recAdminKeepHint: 'Такий запис сайт не видаляє сам.',
  recAdminRemove: 'Видалити',
  // {title} is the stream's title.
  recAdminConfirm: 'Видалити запис «{title}» назавжди? Повернути його не можна.',
  recAdminRemoved: 'Запис видалено.',
  recAdminUntitled: 'Етер без назви',
  // The unit after a size, as in «2,8 ГБ».
  recAdminGigabytes: 'ГБ',
  recAdminMegabytes: 'МБ',
  recAdminWhole: 'Одним файлом',
  recAdminWholeHint: '«Одним файлом» збирає запис для монтажу чи YouTube: відео без змін, звук AAC. Копія чекає на вас добу, а сам запис лишається.',
  recAdminWholeMaking: 'Готую файл: {percent} %',
  recAdminWholeStop: 'Скасувати',
  recAdminWholeReady: 'Завантажити ({size})',
  recAdminWholeUntil: 'чекає до {time}',
  recAdminWholeRemove: 'Прибрати файл',
  // «Вручну» and «Скопіювати опис для ШІ» of the recordings card (В-757, В-758)
  recAdminMFolder: "Тека записів",
  recAdminMEnabled: "Записи",
  recAdminMOn: "увімкнено",
  recAdminMOff: "вимкнено",
  recAdminMVideo: "Відео в записі",
  recAdminMCopy: "як в етері, без перекодування",
  recAdminMAudio: "Звук у записі",
  recAdminMKeep: "Зберігати",
  recAdminMKeepDays: "{n} дн.",
  recAdminMKeepSpace: "доки вистачає місця",
  recAdminMLimits: "Межі",
  recAdminMLimitsText: "усі записи до {max} ГБ, вільними лишати {free} ГБ",
  recAdminMBuffer: "Останні хвилини в пам'яті",
  recAdminMFfmpeg: "FFmpeg",
  recAdminMState: "Запис",
  recAdminMFree: "Вільно на диску",
  recAdminMUsed: "Записи займають",
  recAdminMFfmpegOk: "FFmpeg запускається.",
  recAdminMFfmpegBad: "FFmpeg не запускається, тому записів немає.",
  recAdminMChange1: "Перша команда показує кодувальники, які знає FFmpeg на сервері. Друга — скільки займають записи, третя — скільки місця лишилося на диску.",
  recAdminMChange2: "Кожен запис — окремий файл у теці записів. Видаляйте записи кнопкою «Видалити» нижче: так сайт прибирає і файл, і рядок у списку. Файл, стертий руками, лишиться в списку без відео.",
  recAdminMChange3: "Тека записів лежить у теці даних сайту (рядок data_dir у файлі налаштувань). Щоб записи лягали на інший диск, перенесіть усю теку даних (розділ «Перенесення сайту») і змініть data_dir, а потім перезапустіть SyrnykCast.",
  recAdminMChange4: "Шлях до FFmpeg задається в розділі [media], рядок ffmpeg. Після зміни перезапустіть SyrnykCast.",
  recAdminAiPlace: "Панель автора → Трансляція → Записи етерів",
  recAdminAiDoing: "Сервер SyrnykCast записує етер через FFmpeg у теку на диску.",
  recAdminAiExpected: "Кожен етер записується, і запис з'являється на сторінці «Записи етерів».",

  // ── Chat, studio and moderators: suspicious and blocked links, allowed and blocked domains ──
  linkSuspicious: 'Підозріле посилання',
  linkBlocked: 'Заблоковане посилання',
  linkWhy: 'Не відкривається, бо:',
  // {domain} is a site address, such as «reddit.com».
  linkLooksLike: 'адреса схожа на {domain}, але це інший сайт: шахраї змінюють одну-дві літери',
  linkMixedScripts: 'у назві змішано літери різних абеток, наприклад латинські й кириличні',
  linkPunycode: 'назву записано кодом xn--, який може ховати схожі літери інших абеток',
  linkIpAddress: 'замість назви сайту — IP-адреса',
  linkCredentials: "перед адресою стоїть ім'я чи пароль: так ховають, куди насправді веде посилання",
  linkDisguised: 'адресу записано так, щоб сховати справжній сайт',
  // {scheme} is the start of the link, such as «javascript».
  linkScheme: 'посилання «{scheme}:» не відкриває сторінку, а запускає код чи файл',
  linkShortener: 'скорочене посилання ховає справжню адресу',
  linkBlockedDomain: 'власник сайту заблокував цей домен',
  // {reason} is the list's own reason for blocking the site.
  linkListedReason: 'сайт у переліку заблокованих сайтів, що постачається з програмою. Причина: {reason}',
  linkQueueReason: 'Підозріле посилання',
  // {domain} is a site address, such as «reddit.com».
  linkAllowDomain: 'Дозволити {domain}',
  // {domain} is a site address, such as «reddit.com».
  linkBlockDomain: 'Заблокувати {domain}',
  linkDomainAdded: 'Списки оновлено.',
  linkListsTitle: 'Дозволені й заблоковані домени',
  linkListsHint: 'Посилання на дозволені домени відкриваються одразу, без сторінки-попередження. Посилання на заблоковані ніколи не відкриваються. Один домен у рядку, піддомени враховуються.',
  linkAllowed: 'Дозволені',
  linkBlockedList: 'Заблоковані',
  linkSave: 'Зберегти списки',
  // {known} is a number of sites.
  // {shorteners} is a number of services.
  linkBuiltIn: 'Сайт сам розпізнає підробки {known} відомих сайтів і {shorteners} скорочувачів посилань; нічого не надсилає назовні.',
  // {count} is a number of sites.
  linkProjectTitle: 'Перелік заблокованих сайтів, що постачається з програмою: {count}',
  linkProjectHint: 'Цей перелік веде проєкт, і він оновлюється лише разом із програмою. Посилання на ці сайти не відкриваються, а застосунок не показує їх у списку стрімерів і не дає додати. Вимкнути перелік не можна.',
  linkProjectEmpty: 'У цій версії програми перелік порожній.',
  // {key} is the start of the key that signs the list.
  linkProjectKey: 'ключ {key}…',
  linkListedPlain: 'сайт у переліку заблокованих сайтів, що постачається з програмою',

  // ── Setup wizard: the page, its steps and messages (В-744) ──
  // {url} is a local address; {https} and {media} are port numbers; {folder} is a path; {site} is the site's address.
  wzTitle: 'Налаштування SyrnykCast',
  wzHelp: 'Довідка',
  wzHeading: 'Налаштування сервера',
  wzWhere: '1. Де працюватиме сайт',
  wzModeDomain: 'З власним доменом, для глядачів з інтернету',
  wzModeCloudflare: 'З власним доменом через Cloudflare Tunnel, коли провайдер не дає публічної IP-адреси',
  wzModeVps: 'З власним доменом через свій VPS, коли провайдер не дає публічної IP-адреси: усе разом із відео',
  wzModeLocal: "Лише на цьому комп'ютері, щоб спробувати",
  wzDomain: 'Домен',
  wzDomainHint: 'Наприклад stream.example.ua. Можна вставити й повну адресу з https://: зайве майстер прибере сам.',
  wzDyndnsOn: 'Моя публічна IP-адреса змінюється: хай сервер сам оновлює запис домену (динамічний DNS)',
  wzDnsService: 'Служба DNS',
  wzDnsServiceHint: 'Та, де зараз лежать записи вашого домену.',
  wzDnsCloudflare: 'Cloudflare, запис «DNS only», без проксі',
  wzDnsDesec: 'deSEC, безплатні домени dedyn.io',
  wzDnsToken: 'Токен служби DNS',
  wzDnsHintCloudflare: 'У панелі Cloudflare: My Profile → API Tokens → Create Token → шаблон «Edit zone DNS», у Zone Resources виберіть свій домен. Токен зберігається зашифрованим.',
  wzDnsHintDesec: 'На desec.io увійдіть, відкрийте Token Management і створіть токен. Токен зберігається зашифрованим.',
  wzVpsNote: "VPS — орендований сервер з публічною адресою, від кількох євро на місяць. Цей комп'ютер сам з'єднується з ним через WireGuard, і VPS пересилає сюди глядачів, чат і відео. Провайдер VPS бачить адреси глядачів, як і будь-який провайдер інтернету, але не вміст: HTTPS і відео розшифровує лише цей комп'ютер.",
  wzVpsAddress: 'Адреса VPS',
  wzVpsAddressHint: 'Публічна IPv4-адреса сервера з панелі провайдера VPS, наприклад 203.0.113.5. Запис A домену має вказувати на неї.',
  wzCfSees: 'Що бачить Cloudflare',
  wzCfSees1: 'Cloudflare розшифровує весь трафік сайту на своїх серверах. Він бачить IP-адреси ваших глядачів, сторінки, які вони відкривають, і повідомлення чату. Тобто ви жертвуєте частиною приватності своїх глядачів. Сайт покаже їм спокійну примітку про це.',
  wzCfSees2: 'Інших сайтів SyrnykCast це не стосується: до них ваш сайт і ваш браузер звертаються напряму, не через Cloudflare.',
  wzCfSees3: 'Якщо провайдер дає публічну адресу, хай і змінну, обійдіться без Cloudflare: виберіть «З власним доменом» і налаштуйте динамічний DNS. Відео через тунель глядачі поза домашньою мережею поки не отримають: для нього потрібен VPS або IPv6.',
  wzCfAccept: 'Я розумію, що бачить Cloudflare, і вмикаю тунель',
  wzTunnelToken: 'Токен тунелю',
  wzTunnelTokenHint: 'У панелі Cloudflare: Networking → Tunnels → Create a tunnel. Вставте сюди команду встановлення, яку покаже Cloudflare, цілком: майстер сам візьме з неї токен. Токен зберігається зашифрованим.',
  wzServiceUrl: 'У маршруті Published application вкажіть Service URL: {url}',
  wzExternal: 'Дізнатися мою публічну адресу через ipify.org та icanhazip.com',
  wzAdvanced: 'Додатково: переїзд і порти',
  wzPortsNote: 'Майстер уже вибрав вільні порти. Змінюйте їх, лише якщо перевірка про це попросить.',
  wzPrevious: 'Старий домен',
  wzPreviousHint: 'Заповніть лише під час переїзду. Відвідувачів буде перенаправлено на новий.',
  wzHttpsPort: 'Порт HTTPS',
  wzHttpsPortHint: 'Залиште 443, якщо провайдер його не блокує.',
  wzAppPort: 'Внутрішній порт сервера',
  wzAppPortHint: "Він доступний лише на цьому комп'ютері.",
  wzMediaPort: 'UDP-порт для відео',
  wzCheck: 'Перевірити',
  wzChecking: 'Перевіряю…',
  wzResult: '2. Результат перевірки',
  wzApplyHeading: '3. Застосування',
  wzApplyNote: 'Налаштування збережуться у вашій теці. Для Caddy та брандмауера система попросить пароль адміністратора.',
  wzSave: 'Зберегти й застосувати',
  wzLaunchHeading: '4. Запуск',
  wzLaunch: 'Запустити сервер',
  wzStop: 'Зупинити',
  wzCallFailed: 'Майстер не зміг виконати дію. Запустіть його знову.',
  wzRunCommand: "Якщо вікно підтвердження не з'явилось, виконайте в терміналі:",
  wzVpsScript: 'Скрипт для VPS',
  wzCopyScript: 'Скопіювати скрипт',
  wzCopied: 'Скопійовано',
  wzVpsTunnel: 'Тунель до VPS',
  wzVpsStep1: "1. Під'єднайтеся до VPS (команда ssh з листа чи панелі провайдера VPS), увійдіть як root, вставте цей скрипт у термінал і натисніть Enter. Він містить секретний ключ VPS: нікому його не пересилайте.",
  wzVpsStep2: "2. На цьому комп'ютері виконайте в терміналі одну команду. Вона встановить тунель і службу для нього, тож тунель підніматиметься сам після кожного перезавантаження:",
  wzVpsStep3: "3. У панелі провайдера VPS відкрийте UDP 51820, TCP 80, TCP {https}, UDP {media} і TCP {media}, якщо там є власний брандмауер. Потім натисніть «Перевірити» вгорі: рядок «Тунель до VPS піднято» означає, що все з'єднано. Файли лежать у {folder}.",
  wzSaved: 'Налаштування збережено.',
  wzWaitingAdmin: 'Чекаю на підтвердження адміністратора…',
  wzStepDone: 'готово',
  wzStepError: 'помилка',
  wzNotAllApplied: 'Не все вдалося застосувати.',
  wzStarting: 'Запускаю…',
  wzStarted: 'Сервер запущено.',
  wzCreateOwner: 'Створити обліковий запис власника',
  wzOpenSite: 'Відкрити сайт',
  wzCodeNote: 'Код першого налаштування посилання вже вставить саме. Він знадобиться, лише якщо відкрити сторінку іншим способом:',
  wzOutsideCheck: 'Перевірка ззовні: відкрийте {site}/check з телефона через мобільний інтернет.',
  wzNext: 'Вхід через сервіси й кодування налаштовуються далі в адмінці сайту. Не закривайте цей термінал, поки йде етер.',
  wzNoToken: 'Відкрийте повне посилання, яке показала команда syrnykcast setup.',
  wzStopped: 'Сервер зупинено.',
  wzTokenSaved: 'Збережено. Лиште порожнім, щоб не змінювати.',
  wzPortBusy: 'зараз зайнятий',

  // ── Watch streaks: ordinal words ──
  // Ordinal words by number, separated by commas, starting from 0 (so the third word is for 2). English leaves it empty and writes 2nd, 3rd…; a language with its own words lists them here.
  streakOrdinals: ",,Друга,Третя,Четверта,П'ята,Шоста,Сьома,Восьма,Дев'ята,Десята",

  // ── The page shown while the streamer's server is off (offline.html) ──
  offlinePageTitle: '{name} зараз не в мережі',
  offlineServerOff: 'Сервер зараз вимкнено',
  offlineExplain: "Стример запускає цей сайт під час етерів. Сторінка відкриється сама, коли сервер знову з'явиться в мережі.",
  offlineRetry: 'Спробувати зараз',
  offlineNext: 'Наступний етер',
  offlineWhere: 'Де поспілкуватися',
};
