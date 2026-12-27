// Step-by-step instructions for connecting each sign-in service.
// Button and field names are written as the services show them. They were compared with each
// service's documentation or source in November 2026; services do rename things, so
// docs/guide/platforms holds the same steps and is the place to correct them.

const forgeSteps = (hostName) => [
  { text: `Відкрийте налаштування застосунків на ${hostName} і знайдіть розділ Manage OAuth2 applications.`, page: true },
  { text: 'У блоці Create a new OAuth2 application заповніть поля:', values: [['Application name', 'name'], ['Redirect URIs', 'redirect']] },
  { text: 'Залиште галочку Confidential client і натисніть Create application.' },
  { text: 'Скопіюйте Client ID і Client secret у поля нижче. Секрет показується лише зараз.' },
];

const forgeQuick = {
  tokenPage: (base) => `${base}/user/settings/applications`,
  steps: ['У розділі Access tokens натисніть Generate new token.', 'Назва будь-яка. У Select permissions для user виберіть Read and write і натисніть Generate token.', 'Скопіюйте токен у поле нижче й натисніть кнопку.'],
};

export const GUIDES = [
  {
    id: 'twitch',
    purpose: 'Вхід глядачів через Twitch. Ці самі ключі потрібні боту й спільному чату.',
    page: () => 'https://dev.twitch.tv/console/apps/create',
    pageText: 'Відкрити консоль Twitch',
    steps: [
      { text: 'Увійдіть у консоль розробника. Twitch дає створити застосунок лише акаунту з увімкненим двофакторним входом.', page: true },
      { text: 'На сторінці Register Your Application заповніть поля:', values: [['Name (має бути унікальною на всьому Twitch)', 'name'], ['OAuth Redirect URLs', 'redirect'], ['Ще одна адреса в OAuth Redirect URLs, кнопка Add. Вона потрібна, щоб підключати бота з цього комп\'ютера', 'local']] },
      { text: 'У полі Category виберіть Chat Bot. Якщо є поле Client Type, виберіть Confidential. Поставте позначку I\'m not a robot і натисніть Create.' },
      { text: 'У списку застосунків натисніть Manage. Скопіюйте Client ID, потім натисніть New Secret і скопіюйте секрет у поля нижче.' },
    ],
  },
  {
    id: 'github',
    purpose: 'Вхід глядачів через GitHub.',
    page: () => 'https://github.com/settings/applications/new',
    pageText: 'Відкрити форму GitHub',
    steps: [
      { text: 'Відкрийте форму нового застосунку OAuth.', page: true },
      { text: 'Заповніть поля:', values: [['Application name', 'name'], ['Homepage URL', 'home'], ['Authorization callback URL', 'redirect']] },
      { text: 'Enable Device Flow не вмикайте. Натисніть Register application.' },
      { text: 'Скопіюйте Client ID. Натисніть Generate a new client secret і скопіюйте секрет у поля нижче: GitHub покаже його лише один раз.' },
    ],
  },
  {
    id: 'gitlab',
    purpose: 'Вхід глядачів через GitLab.com або ваш сервер GitLab.',
    server: 'https://gitlab.com',
    serverHint: 'Порожнє поле означає gitlab.com.',
    page: (base) => `${base}/-/user_settings/applications`,
    pageText: 'Відкрити застосунки GitLab',
    steps: [
      { text: 'Відкрийте застосунки свого профілю й натисніть Add new application.', page: true },
      { text: 'Заповніть поля:', values: [['Name', 'name'], ['Redirect URI', 'redirect']] },
      { text: 'Залиште Confidential увімкненим, у Scopes позначте лише read_user і натисніть Save application.' },
      { text: 'Скопіюйте Application ID у поле Client ID, а Secret у поле секрету.' },
    ],
    quick: {
      needsOwnServer: true,
      intro: 'Працює лише на вашому сервері GitLab і лише з токеном адміністратора. На gitlab.com застосунок створюється вручну.',
      tokenPage: (base) => `${base}/-/user_settings/personal_access_tokens`,
      steps: ['Створіть особистий токен адміністратора з дозволом api.', 'Скопіюйте токен у поле нижче й натисніть кнопку.'],
    },
  },
  {
    id: 'codeberg',
    purpose: 'Вхід глядачів через Codeberg.',
    server: 'https://codeberg.org',
    serverHint: 'Порожнє поле означає codeberg.org.',
    page: (base) => `${base}/user/settings/applications`,
    pageText: 'Відкрити налаштування Codeberg',
    steps: forgeSteps('Codeberg'),
    quick: forgeQuick,
  },
  {
    id: 'forgejo',
    purpose: 'Вхід глядачів через ваш сервер Forgejo.',
    server: '',
    page: (base) => `${base}/user/settings/applications`,
    pageText: 'Відкрити налаштування Forgejo',
    steps: forgeSteps('вашому сервері'),
    quick: forgeQuick,
  },
  {
    id: 'gitea',
    purpose: 'Вхід глядачів через ваш сервер Gitea.',
    server: '',
    page: (base) => `${base}/user/settings/applications`,
    pageText: 'Відкрити налаштування Gitea',
    steps: forgeSteps('вашому сервері'),
    quick: forgeQuick,
  },
  {
    id: 'fluxer',
    purpose: 'Вхід глядачів через Fluxer.',
    server: 'https://api.fluxer.app',
    serverHint: 'Порожнє поле означає fluxer.app. Адресу вписують лише для власного сервера Fluxer.',
    page: () => 'https://web.fluxer.app',
    pageText: 'Відкрити Fluxer',
    steps: [
      { text: 'У Fluxer натисніть свою аватарку внизу ліворуч, відкрийте User Settings і розділ Applications. Якщо його немає, увімкніть Developer Mode в налаштуваннях застосунку.', page: true },
      { text: 'Натисніть New Application і заповніть поля. Redirect URI додається до застосунку:', values: [['Назва', 'name'], ['Redirect URI', 'redirect']] },
      { text: 'Скопіюйте Application ID у поле Client ID, а Client Secret у поле секрету. Секрет видно лише під час створення.' },
    ],
  },
  {
    id: 'google',
    purpose: 'Вхід глядачів, які приходять з YouTube. Сайт отримує лише ім\'я, аватарку й постійний номер акаунта, без пошти й доступу до YouTube.',
    page: () => 'https://console.cloud.google.com/auth/clients',
    pageText: 'Відкрити Google Cloud',
    steps: [
      { text: 'Створіть у Google Cloud окремий проєкт для входу глядачів: список проєктів угорі, New project. Так бот і вхід не заважатимуть один одному.' },
      { text: 'Відкрийте Google Auth Platform, Branding, натисніть Get Started. Вкажіть назву й пошту, в Audience виберіть External, додайте контактну пошту, погодьтеся з правилами й натисніть Create.', link: ['https://console.cloud.google.com/auth/branding', 'Відкрити Branding'] },
      { text: 'В Audience натисніть Publish app, інакше ввійти зможуть лише додані вручну тестові акаунти.', link: ['https://console.cloud.google.com/auth/audience', 'Відкрити Audience'] },
      { text: 'На сторінці Clients натисніть Create Client і виберіть Web application. В Authorized redirect URIs додайте адресу:', page: true, values: [['Адреса сайту', 'redirect']] },
      { text: 'Натисніть Create і скопіюйте Client ID та Client secret у поля нижче. Секрет показується лише один раз.' },
    ],
  },
  {
    id: 'patreon',
    purpose: 'Вхід патронів вашої сторінки Patreon. Сайт отримує лише ім\'я, аватарку й номер акаунта, без пошти. Платіж патрона, який увійшов так, дає рівень сайту, якщо ви зіставили рівні в розділі Patreon.',
    page: () => 'https://www.patreon.com/portal/registration/register-clients',
    pageText: 'Відкрити портал Patreon',
    steps: [
      { text: 'Увійдіть на patreon.com акаунтом автора й відкрийте сторінку Clients & API Keys у порталі розробника.', page: true },
      { text: 'Створіть клієнта: вкажіть назву й опис, а в Redirect URIs вставте адресу. Версію API виберіть 2, якщо портал питає:', values: [['Назва', 'name'], ['Redirect URIs', 'redirect']] },
      { text: 'Скопіюйте Client ID і Client Secret у поля нижче. Інші ключі цієї сторінки, токени автора, сайту не потрібні.' },
    ],
  },
  {
    id: 'youtube',
    purpose: 'Лише для бота й спільного чату. Для входу глядачів є окрема картка Google.',
    page: () => 'https://console.cloud.google.com/auth/clients',
    pageText: 'Відкрити Google Cloud',
    steps: [
      { text: 'У Google Cloud створіть проєкт: список проєктів угорі сторінки, New project.' },
      { text: 'Увімкніть YouTube Data API v3 кнопкою Enable.', link: ['https://console.cloud.google.com/apis/library/youtube.googleapis.com', 'Відкрити YouTube Data API'] },
      { text: 'Відкрийте Google Auth Platform, Branding, натисніть Get Started. Вкажіть назву й пошту, в Audience виберіть External, додайте контактну пошту, погодьтеся з правилами й натисніть Create.', link: ['https://console.cloud.google.com/auth/branding', 'Відкрити Branding'] },
      { text: 'В Audience натисніть Add users у блоці Test users і додайте Google-акаунт бота. Поки застосунок у режимі Testing, Google скасовує доступ через 7 днів, і бота доведеться підключати знову. Щоб цього уникнути, опублікуйте застосунок там само кнопкою Publish app.', link: ['https://console.cloud.google.com/auth/audience', 'Відкрити Audience'] },
      { text: 'На сторінці Clients натисніть Create Client і виберіть Web application. В Authorized redirect URIs кнопкою Add URI додайте:', page: true, values: [['Адреса сайту', 'redirect'], ['Адреса на цьому комп\'ютері, щоб підключати бота звідси', 'local']] },
      { text: 'Натисніть Create і скопіюйте Client ID та Client secret у поля нижче. Секрет показується лише один раз.' },
    ],
  },
];

/** Ways to sign in that need nothing from the owner. */
export const WITHOUT_KEYS = [
  ['Steam', 'Глядач підтверджує акаунт на сайті Steam.'],
  ['Fediverse і PeerTube', 'Глядач вписує одноразовий код у свій профіль.'],
  ['Bluesky', 'Те саме: код у профілі.'],
  ['Forgejo і Gitea, кожен окремою кнопкою, на будь-якому сервері', 'Код у профілі, без застосунку на тому сервері.'],
  ['Власний домен', 'Глядач кладе файл із кодом на свій сайт.'],
];
