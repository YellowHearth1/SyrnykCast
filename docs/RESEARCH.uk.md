# Перевірені факти

[English](RESEARCH.md)

Усе нижче перевірено 18 листопада 2026 у першоджерелах або на цьому комп'ютері. Перш ніж покладатися
на факт через кілька місяців, перевірте його знову: API платформ змінюються.

## Обладнання для перевірок

- Linux, старша відеокарта NVIDIA, драйвер 580.
- Встановлено `ffmpeg-legacy-580xx` (FFmpeg 9.0.2). `h264_nvenc` і `hevc_nvenc` кодують успішно, три
  паралельні сеанси H.264 теж пройшли. `av1_nvenc` на цій карті падає з `Invalid argument`: ця відеокарта
  не має апаратного AV1.
- OBS Studio 33.0.1, Caddy 2.11.9, Chromium. Firefox не встановлено.
- `ffnvcodec-headers` у системі вже версії 13.1, тому збірка проти них без патча не сумісна з драйвером 580.

## Затримка і OBS

- [OBS WHIP](https://obsproject.com/kb/whip-streaming-guide): вихід WebRTC, цільова затримка менша за секунду.
- Симулкаст (кілька якостей без перекодування на сервері) є в OBS 32.1.0 і новіших: 1–4 шари,
  3 шари = 100/66/33 %. Кодує сам OBS, тому серверу не потрібен NVENC.
- Bearer Token у WHIP дорівнює ключу трансляції.
- FFmpeg 9 має мультиплексор `whip`, його можна використати для автотестів.

## Twitch ([чат](https://dev.twitch.tv/docs/chat/), [Chat API](https://dev.twitch.tv/docs/api/reference/chat), [модерація](https://dev.twitch.tv/docs/api/reference/moderation), [EventSub WebSocket](https://dev.twitch.tv/docs/eventsub/handling-websocket-events/))

- Рекомендований шлях: EventSub і Twitch API, IRC вважається історичним.
- Ліміт на користувача: 20 повідомлень за 30 с; 100 за 30 с для стримера, модератора або VIP;
  1 повідомлення на секунду в каналі, якщо бот не модератор і не VIP.
- `POST /helix/chat/messages`: до 500 символів, `reply_parent_message_id`, відповідь містить `is_sent`
  і `drop_reason`. Токен користувача: `user:write:chat`.
- `POST /helix/moderation/bans`: `moderator:manage:banned_users`, таймаут 1–1 209 600 с, причина до 500 символів.
- `DELETE /helix/moderation/bans` знімає бан або таймаут. `DELETE /helix/moderation/chat` видаляє повідомлення молодше 6 годин.
- EventSub: `wss://eventsub.wss.twitch.tv/ws`, 10 с на підписку після `session_welcome`, повторне
  підключення за `reconnect_url`, пропущені під час розриву події не повторюються.
- Токени коду авторизації потребують `client_secret`. Токен живе близько 4 годин.

## YouTube ([квоти](https://developers.google.com/youtube/v3/determine_quota_cost), [потік чату](https://developers.google.com/youtube/v3/live/streaming-live-chat), [insert](https://developers.google.com/youtube/v3/live/docs/liveChatMessages/insert))

- 10 000 одиниць квоти на добу за замовчуванням.
- `liveChatMessages.list` 5, `streamList` 5 за виклик, `insert` 20, `delete` 20.
- `liveChatBans.insert` і `delete` коштують по 200 одиниць.
- `streamList` працює через gRPC: `youtube.googleapis.com:443`, сервіс
  `youtube.api.v3.V3DataLiveChatMessageService`, метод `StreamList`, продовження через `next_page_token`.
- У тихому чаті потік може мовчати довго (чи шле YouTube тоді щось іще, не перевірено), тож з'єднання, що померло без
  слова, від нього не відрізнити. Питати
  «чи ти ще тут» через HTTP/2 частіше, ніж раз на 5 хвилин, не можна: сервер gRPC типово закриває таке з'єднання після
  двох зайвих запитань ([gRPC](https://github.com/grpc/grpc/blob/master/doc/keepalive.md), перевірено 29.12.2026).
  Тому часті запитання ставить система (TCP keepalive: через 30 с тиші, тричі що 10 с), а HTTP/2 — раз на 310 с.
- Тобто на добу вистачить максимум на 500 повідомлень у YouTube або 50 банів, якщо не робити нічого іншого.
- Документація `insert` не називає максимальну довжину. У коді стоїть обережні 200 символів, **це припущення**.

## Fluxer ([OAuth2](https://docs.fluxer.com/http-api/oauth2/), [вебхуки](https://docs.fluxer.com/http-api/webhooks/))

- Адресу API треба брати з `/.well-known/fluxer` на домені екземпляра, версія API `/v1`.
- OAuth: `GET /v1/oauth2/authorize`, `POST /v1/oauth2/token`, форма, PKCE S256, область `identify`.
- Користувач: `GET /v1/users/@me`.
- Вебхук: `POST /v1/webhooks/{id}/{token}`, поля `content`, `username`, `avatar_url`, `embeds`,
  60 запитів на хвилину. Згадки без `allowed_mentions` нікого не сповіщають.
- `https://fluxer.app/.well-known/fluxer` під час перевірки не віддав JSON, адресу API треба
  підтвердити на справжньому екземплярі.

## Інші провайдери входу

- Codeberg (Forgejo): `/login/oauth/authorize`, `/login/oauth/access_token`, `/login/oauth/userinfo`, PKCE S256.
- Bluesky: `public.api.bsky.app/xrpc/app.bsky.actor.getProfile` віддає постійний `did`, `handle`, `description`.
- Steam: OpenID 2.0, `https://steamcommunity.com/openid/login`.

## Типові вади входу через Fediverse (17.11.2026)

Це висновки з читання коду, живої атаки не проводилось.

1. Ключ особи в базі — введений рядок акаунта, а не постійний IRI актора. `@a@b` і `a@b` стають різними
   особами, хоча це той самий акаунт.
2. Короткий код підтвердження, спроби якого лічаться на анонімний сеанс, а не на цільовий акаунт: новий сеанс
   безплатний, тож код чужого акаунта можна вгадувати знову й знову, а успіх прив'язує сеанс до наявної людини.
3. Зайнятість імені перевіряється точним збігом, тож схожі імена не ловляться.

Наша відповідь: особу визначає постійний ідентифікатор провайдера (IRI актора, DID, числовий id), доказ
володіння — випадковий код 128 біт у профілі, який читається з домашнього сервера, ім'я в чаті захищено
від схожих написань.

## Donatello

Офіційна сторінка `donatello.to/panel/doc-api` доступна лише після входу, тому нижче дані з відкритого клієнта
[donatello-py](https://github.com/hampta/donatello-py) (MIT). Перед реалізацією їх треба звірити з панеллю власника.

- API: `https://donatello.to/api/v1/`, заголовок `X-Token`, запити `me`, `donates`, `clients`.
- Сповіщення в реальному часі: опитування `https://donatello.to/widget/{widget_id}/token/{token}/info`.
- Поля донату: `clientName`, `message`, `amount`, `currency`, `source`, `image`, `sound`, `video`, `interactionMedia`,
  `interactionMediaStartTime`, `goalWidgetName`, `manuallyApproved`, `ban`, `isPublished`.
- У справжніх відповідях (грудень 2026): `page` у `/me` буває і назвою, і повною адресою сторінки; `pubId` буває порожнім;
  назва збору приходить разом із шаблонами у фігурних дужках; `message` буває довшим за 300 знаків; `/clients` називає
  лише десятьох найщедріших.
- Колбек додає `isSubscription`, `isPaidFee` і `show`. `interactionMedia` порожнє, коли відео немає;
  `interactionMediaStartTime` — секунда початку, хоч би й текстом. Скільки секунд відео оплачено, не сказано.
- `/subscribers` не читає жоден відкритий клієнт (28.12.2026 переглянуто donatello-py і ще одну бібліотеку: у них лише
  `me`, `donates` і `clients`), тож назви його полів звірити ще ні з чим, крім `twitchName`.

## Донати й збори (перевірено 5 грудня 2026)

**Donatello.** Документація API лише після входу. Ключ видається в панелі одного акаунта, `/me` повертає його
сторінку: ключ бачить лише донати цього акаунта, OAuth для підключення багатьох стримерів одним застосунком немає
(висновок із [donatello-py](https://github.com/hampta/donatello-py)). `/api/v1/subscribers` без ключа відповідає 401,
`/goals` і `/webhooks` — 404: запиту для зборів немає. У донаті є поле `goal` — назва збору
([sogeBot](https://github.com/sogebot/sogeBot/blob/HEAD/src/integrations/donatello.ts)). Ліміт близько 15 запитів на
хвилину на ключ — за стороннім клієнтом, не перевірено.

**monobank** ([документація](https://api.monobank.ua/docs/)):
- `/personal/client-info` → `jars[]`: `id`, `sendId`, `title`, `description`, `currencyCode`, `balance`, `goal` (у
  копійках). `statement/{account}` (рахунок) приймає id банки, поле `comment` — коментар донора. Обидва запити — раз на 60 с,
  період виписки до 2 682 000 с (31 день).
- `/personal/webhook` надсилає `StatementItem` на кожну зміну балансу рахунків і банок; повтор через 60 і 600 с, після
  третьої невдачі вебхук вимикається. В особистому API лише читання й встановлення вебхука.
- Самостійно розміщений сайт може працювати на особистому токені: корпоративний API потрібен, коли дані клієнтів
  ідуть на сервери розробника.
- Чужа банка — лише недокументований `GET https://api.monobank.ua/bank/jar/{longJarId}` (`amount`, `goal`,
  `currency`, `title`, `ownerName`); `sendId` перетворюється на `longJarId` запитом до `send.monobank.ua/api/handler`
  ([go-monobank-sdk](https://github.com/OlexiyOdarchuk/go-monobank-sdk/blob/HEAD/jar/jar.go), MIT). Може змінитися
  без попередження.
- Офіційний [віджет банки](https://monobank.ua/knowledge-base/videos/instruktsiya-z-vykorystannya-vidzhetu-dlya-banky)
  для стриму: прогрес, поповнення, QR-код.
- Регулярний платіж можна налаштувати лише фонду («Заплановані платежі» → «Благодійність»,
  [blago-banka](https://monobank.ua/blago-banka)), не довільній банці.

**ПриватБанк.** [Конверти](https://privatbank.ua/envelopes-p24): до 15 на людину, поповнення за посиланням чи
QR-кодом, ціль і прогрес, віджети для OBS; API, вебхука й коментарів донорів не описано. Для ФОП —
[Автоклієнт](https://privatbank.ua/business/intehratsiya): `GET acp.privatbank.ua/api/statements/transactions`,
надходження `TRANTYPE=C`, призначення `OSND`, права токена звужуються; не частіше запиту на секунду; вебхуків немає.
Особистих виписок для фізосіб у відкритому API немає.

## Fluxer: запрошення й ролі (перевірено 5 грудня 2026)

- Бот створює запрошення `POST /v1/channels/{id}/invites` з `max_uses` (0–100), `max_age` (до 604 800 с), `unique`;
  потрібні права `CREATE_INSTANT_INVITE` і `VIEW_CHANNEL` ([invites](https://docs.fluxer.com/http-api/invites/)).
- Роль: `PUT`/`DELETE /v1/guilds/{g}/members/{u}/roles/{r}`, право `MANAGE_ROLES`, роль бота вища за видавану;
  учасника видно через `GET /v1/guilds/{g}/members/{u}` ([guild-members](https://docs.fluxer.com/http-api/guild-members/)).
- Області OAuth лише `identify`, `email`, `guilds`, `connections`, `bot`; аналога `guilds.join` немає
  ([oauth2](https://docs.fluxer.com/http-api/oauth2/)).
- Федерація — у планах, чернетка на початок 2027 року ([roadmap-2026](https://fluxer.com/blog/roadmap-2026)); самостійне
  розміщення вже безплатне. `fluxer.app` переадресовує на `fluxer.com`.

## Озвучення без зовнішніх служб (перевірено 5 грудня 2026)

- Piper (GPL-3.0, розробка в [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl)); українські голоси
  ([piper-voices/uk_UA](https://huggingface.co/rhasspy/piper-voices/tree/main/uk/uk_UA)): `lada`, `mykyta`,
  `oleksa`, `tetiana` — Apache-2.0, `ukrainian_tts` (3 голоси) — CC0. Пакети Rust: `piper-rs` 0.2.0 (MIT),
  `sherpa-onnx` 2.0.3 (Apache-2.0).
- RHVoice: Анатоль і Наталя — LGPL 2.1, Маріанна й Володимир — CC BY-ND 4.0. espeak-ng має українську.
- `speechSynthesis` у браузері: Firefox на Linux — через speech-dispatcher; Chromium на Linux без
  `--enable-speech-dispatcher` голосів не має; голоси Google у Chrome для комп'ютера мережеві (`localService: false`);
  Chrome на Android бере системні голоси. Швидкість Piper на процесорі й звучання голосів не перевірялися.

## Дзеркала WebRTC (перевірено 5 грудня 2026)

- MediaMTX (MIT) тягне потік з іншого сервера WebRTC джерелом `whep://` / `wheps://`
  ([mediamtx.yml](https://github.com/bluenviron/mediamtx/blob/main/mediamtx.yml)). mediasoup з'єднує роутери на різних
  машинах через PipeTransport ([API](https://mediasoup.org/documentation/v3/mediasoup/api/)); Janus VideoRoom має
  `rtp_forward` і каскад кімнат ([videoroom](https://janus.conf.meetecho.com/docs/videoroom.html)).
- LiveKit у власному розміщенні тримає кімнату на одному вузлі, а найближчий сервер вибирає GeoDNS; сітка між
  регіонами — лише в LiveKit Cloud ([distributed](https://docs.livekit.io/home/self-hosting/distributed/)). Broadcast Box
  каскаду не має.
- Франкфурт — Токіо туди й назад: 218–255 мс, зазвичай 220–225 мс ([WonderNetwork](https://wondernetwork.com/pings/Frankfurt/Tokyo)).

## Етер без статичної IP-адреси: Cloudflare, динамічний DNS, свій VPS (В-738, В-739, перевірено 12 грудня 2026)

Питання: як стримити, коли провайдер не дає статичної адреси або не дає публічної взагалі (CGNAT), і чого це коштує
приватності. Перевірено за документацією; справжнього облікового запису Cloudflare й VPS у проєкту немає, тож живий
тунель, TURN і ретранслятор **не перевірено**.

**Cloudflare Tunnel (`cloudflared`).**
- Публічна назва тунелю пропускає HTTP і HTTPS до місцевої служби (`service: http://localhost:8000`); TCP, SSH, RDP
  і SMB ідуть лише через WebSocket і потребують `cloudflared` у відвідувача, UDP для публічної назви немає
  ([протоколи](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/routing-to-tunnel/protocols/)).
  WebSocket Cloudflare пропускає без налаштувань ([WebSockets](https://developers.cloudflare.com/network/websockets/)).
  Отже сайт, чат, WHIP і WHEP (звичайні запити HTTP з SDP) тунелем пройдуть, а саме відео WebRTC (UDP) — ні.
- `cloudflared` сам відкриває вихідні з'єднання до Cloudflare на порт 7844 (TCP для `http2`, UDP для `quic`); вхідні
  порти на роутері не потрібні ([брандмауер](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/tunnel-with-firewall/)).
- Тунель, створений у панелі Cloudflare, запускається одним токеном: `cloudflared tunnel run --token …` або змінна
  `TUNNEL_TOKEN` (також `TUNNEL_TOKEN_FILE`); хто має токен, той запускає тунель
  ([параметри](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/configure-tunnels/run-parameters/)).
  Кроки в панелі: **Networking → Tunnels → Create a tunnel**, потім **Routes → Add route → Published application**,
  у **Service URL** — місцева адреса. Для цього домен має бути доданий до Cloudflare
  ([створення тунелю](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/get-started/create-remote-tunnel/)).
- Без облікового запису й домену є Quick Tunnel (`trycloudflare.com`): адреса нова при кожному запуску, жодної
  гарантії роботи, до 200 одночасних запитів (далі `429`), без Server-Sent Events, лише для перевірок і розробки
  ([Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)). Для етеру не годиться:
  адреса сайту, входи через Twitch і YouTube та посилання ламаються з кожним перезапуском.
- Пакунок `cloudflared` 2026.12.0-1 є в сховищі `extra` Arch (Apache-2.0, `pacman -Si cloudflared` 12.12.2026).
  ArchWiki зауважує, що пакунок не має файлу служби ([Cloudflared](https://wiki.archlinux.org/title/Cloudflared)).
- **Відео через Cloudflare по HTTP заборонене умовами.** Service-Specific Terms дозволяють Cloudflare вимкнути чи
  обмежити CDN, якщо ним без платних служб (Stream, Images тощо) віддають відео чи непропорційно багато великих файлів
  ([умови](https://www.cloudflare.com/service-specific-terms-application-services/),
  [пояснення 2023 року](https://blog.cloudflare.com/updated-tos/)). Тому запасний потік HLS через тунель SyrnykCast
  не пропонує.

**Що бачить Cloudflare.** TLS закінчується на серверах Cloudflare: він бачить сторінки, чат і запити розшифрованими
та IP-адреси глядачів. До сервера він додає `CF-Connecting-IP` (адреса відвідувача, одна) і, коли ввімкнено
**IP Geolocation** (є на безплатному плані), `CF-IPCountry` (дві літери; `XX` — країну не знайдено, `T1` — Tor).
Cloudflare сам радить спершу переконатися, що запит справді прийшов від нього, і лише потім вірити цим заголовкам
([заголовки](https://developers.cloudflare.com/fundamentals/reference/http-headers/),
[геолокація](https://developers.cloudflare.com/network/ip-geolocation/)). Із тунелем це забезпечує окремий місцевий
порт, до якого підключається лише свій `cloudflared`.

**Cloudflare Realtime TURN.** `turn.cloudflare.com`: UDP 3478 (запасний 443), TCP 3478 (запасний 80), TLS 5349
(запасний 443); STUN `stun.cloudflare.com:3478` безплатний. Межі на одне виділення (allocation): понад 5 нових
адрес за секунду, 5–10 тис. пакетів і 50–100 Мбіт/с ([TURN](https://developers.cloudflare.com/realtime/turn/)).
Ціна — $0,05 за ГБ вихідного трафіку, перші 1000 ГБ на місяць безплатні, спільно з SFU
([ціни](https://developers.cloudflare.com/realtime/sfu/platform/pricing/)). Облікові дані: на сервері лежить ключ
TURN, сервер просить у `rtc.live.cloudflare.com/v1/turn/keys/<id>/credentials/generate-ice-servers` короткочасні
логін і пароль із заданим `ttl` і віддає браузеру готовий `iceServers`; їх можна відкликати
([облікові дані](https://developers.cloudflare.com/realtime/turn/generate-credentials/)). **Обмеження SyrnykCast:**
ретранслятор відео (str0m 0.26) працює в режимі ICE-lite і сам перевірок не починає, а клієнта TURN не має. За CGNAT
TURN у браузера глядача нічого не дає: до сервера однаково не достукатися. Потрібен клієнт TURN у самому сервері
(виділення на TURN, дозволи для адрес глядачів, пересилання) — окрема робота, не зроблено. Орієнтир вартості:
100 глядачів × 3 Мбіт/с × 2 год ≈ 270 ГБ, тобто безплатної частини вистачає на кілька таких етерів на місяць.

**Динамічний DNS (публічна, але змінна адреса).** Тут посередник не потрібен: запис A домену вказує прямо на
домашню адресу, і його треба оновлювати, коли вона змінюється.
- API Cloudflare DNS: `PATCH /zones/{zone_id}/dns_records/{dns_record_id}` з дозволом токена `DNS Write`; з
  `"proxied": false` запис лишається «лише DNS» і трафік через Cloudflare не йде
  ([API](https://developers.cloudflare.com/api/resources/dns/subresources/records/methods/edit/),
  [динамічні адреси](https://developers.cloudflare.com/dns/manage-dns-records/how-to/managing-dynamic-ip-addresses/)).
  TTL «Auto» для запису «лише DNS» — 300 с, найменший для всіх тарифів, крім Enterprise, — 60 с
  ([TTL](https://developers.cloudflare.com/dns/manage-dns-records/reference/ttl/), перевірено 30.12.2026).
- deSEC (некомерційна служба, безплатні домени `dedyn.io`): `GET https://update.dedyn.io/?hostname=…&myipv4=…` із
  заголовком `Authorization: Token …`, відповідь `good` за протоколом dyndns2; оновлення обмежені за частотою
  ([deSEC dynDNS](https://desec.readthedocs.io/en/latest/dyndns/update-api.html)).
- `ddclient` 4.0.0 (GPL-2.0) є в `extra` і вміє багато служб, але це ще одна програма з власним файлом налаштувань.
- Свою зовнішню адресу сервер дізнається без сторонніх служб від роутера (NAT-PMP, уже є в майстрі) або від
  `api.ipify.org` / `icanhazip.com`, як майстер робить зараз.
- **Обмеження SyrnykCast:** адресу відео (`media.announce`) сервер визначає один раз під час запуску, тож після зміни
  домашньої адреси глядачам потрібен перезапуск сервера, доки ретранслятор не вміє міняти її на ходу.

**Свій VPS-ретранслятор (без Cloudflare).** Домашній комп'ютер тримає вихідне з'єднання WireGuard до VPS, а VPS
перенаправляє TCP 80 і 443 та UDP-порт відео в тунель (DNAT і маскування в nftables). Працює все, разом з відео й
видачею сертифіката Caddy вдома; провайдер VPS бачить лише зашифрований трафік і адреси глядачів, як будь-який
провайдер. `wireguard-tools` є в `extra` (`pacman -Si`, 12.12.2026). Типово VPS коштує кілька євро на місяць.
Не перевірено: справжній VPS у проєкту немає.

**IPv6.** Багато провайдерів із CGNAT для IPv4 дають публічну IPv6-адресу. Тоді глядачі з IPv6 можуть дістатися
сервера напряму. Сервер зараз оголошує для відео лише IPv4 (`announce_address`), тож цей шлях потребує доробки.
Не перевірено.

**План (В-738, В-739).**

| Що визначив майстер | Що він пропонує | Що робить людина |
|---|---|---|
| Публічна адреса не змінювалась, зворотне ім'я не схоже на динамічне | напряму, як досі (Caddy, порти) | перенаправляє порти на роутері |
| Публічна, але змінна адреса (історія адрес, ім'я `dyn`, `pool`, `dhcp`…) | динамічний DNS через API Cloudflare (запис «лише DNS») або deSEC; програма сама оновлює запис | створює токен у панелі служби й вставляє його |
| Роутер має службову адресу (CGNAT) або адреса роутера не збігається з публічною | свій VPS-ретранслятор (усе працює, без розшифрування) або Cloudflare Tunnel (сайт і чат; відео — лише коли буде клієнт TURN або IPv6) | орендує VPS або створює обліковий запис Cloudflare, додає домен, створює тунель і вставляє токен |
| Нічого не вдалося визначити | показує всі шляхи з поясненням, як перевірити самому | порівнює адресу роутера з публічною |

Майстер визначає випадок сам: місцева адреса з приватного діапазону, зовнішня адреса роутера за NAT-PMP, публічна
адреса від служби перевірки, історія публічних адрес (`ip-history.json`) і зворотне DNS-ім'я. Висновок — чиста функція
з тестами (`wizard::classify_network`).

Cloudflare Tunnel типово вимкнений. Перед увімкненням стример бачить попередження (Cloudflare розшифровує трафік,
бачить адреси глядачів і вміст сторінок). На сайті за тунелем глядачі бачать спокійну примітку. Сервер слухає
окремий місцевий порт для `cloudflared` і лише на ньому бере адресу з `CF-Connecting-IP` і країну з `CF-IPCountry`;
запит до звичайного порту чи до місцевих дверей власника з такими заголовками не отримує нічого особливого, а місцеві
двері його відхиляють. Сервер сам запускає `cloudflared` з токеном, що зберігається зашифрованим, і передає його
через змінну середовища, а не в командному рядку.

В-739: сайт за посередником сам оголошує це в описі сайту (`/api/v1/site`, поле `proxy`). Сам він ходить до інших
сайтів напряму (вихідні запити сервера не йдуть через тунель), а браузер стримера, що заходить на чужий етер, іде на
чужий сайт напряму. Інші сайти не надсилають такому сайтові через посередника нічого, що виказує їхніх людей:
правило для майбутніх загальних чатів і листування — `docs/MESSENGER-PROTOCOL.md`, розділ 4.

## Розпізнавання музики за звучанням (перевірено 5 грудня 2026)

- Повністю відкритого розпізнавача довільних комерційних пісень з публічною базою, що впізнає уривок посеред треку,
  не знайдено.
- [SongRec](https://github.com/marin-m/SongRec): Rust, GPL-3.0; на сервери Shazam іде лише відбиток звуку; API Shazam
  неофіційний.
- AcoustID: «designed for identifying full audio files», уривків не впізнає ([FAQ](https://acoustid.org/faq));
  безплатно лише некомерційно, потрібен ключ застосунку, з 01.01.2027 — і ключ користувача
  ([webservice](https://acoustid.org/webservice)).
- Власна база еталонів, уривки посеред треку: [audfprint](https://github.com/dpwe/audfprint) (Python, MIT),
  [Dejavu](https://github.com/worldveil/dejavu) (Python, MIT), [Olaf](https://github.com/JorenSix/Olaf) (C, AGPL-3.0;
  попереджає про патенти US7627477 і US6990453), [Panako](https://github.com/JorenSix/Panako) (Java, AGPL-3.0).
  Публічна база Echoprint більше не відповідає.

## Списки блокування Fediverse (перевірено 5 грудня 2026)

Відкриті списки, які ведуть і зараз; вхід ніде не потрібен, ліцензій на самі списки немає (крім Seirdy):

| Список | Адреса | Формат | Доменів | Оновлення | Правила |
|---|---|---|---|---|---|
| IFTAS DNI | [about.iftas.org](https://about.iftas.org/library/iftas-dni-list/), файл `iftas-dni-latest.csv` | CSV Mastodon, причини в `#public_comment` | 98 | файл 23.11.2026 | ручний огляд IFTAS; IFTAS сам пропонує його для автоматизації |
| IFTAS CARIAD 51/66/80 % і Omnibus | [оновлення 08.09.2026](https://about.iftas.org/2026/09/08/updates-to-iftas-denylists-and-access-options/), таблиці Google | CSV Mastodon | 224 / 125 / 54; Omnibus 291 | огляд щонайменше щокварталу | консенсус блокувань; старий `iftas-cariad-latest.csv` прибрано 30.09.2026 |
| The Bad Space | `tweaking.thebad.space/exports/mastodon/{90…20}` | CSV Mastodon (інший порядок стовпців) | 38 (90 %) … 377 (80 %) … 2441 (20 %) | генерується на льоту | запис є, коли його модерували щонайменше 2 з 8 серверів-джерел ([about](https://tweaking.thebad.space/about)) |
| Garden Fence | [github.com/gardenfence/blocklist](https://github.com/gardenfence/blocklist) | CSV Mastodon або текст | 140 | щотижня, 29.11.2026 | блокують sunny.garden і більшість еталонних серверів; README дозволяє автоматичний імпорт |
| Seirdy FediNuke і Tier-0 | [seirdy.one/pb/](https://seirdy.one/posts/2023/05/02/fediverse-blocklists/) `FediNuke.txt`, `tier0.csv` | текст; CSV без `#` у заголовку | 163; 374 | 01.07.2025, не оновлюється | Tier-0 — домен блокують ≥15 з 27 списків-джерел; ліцензія CC-BY-SA, але автор просить звернутися до нього, перш ніж брати списки в інший проєкт про блокування |
| Публічні блокування серверів | `https://<сервер>/api/v1/instance/domain_blocks` | JSON: `domain`, `digest`, `severity`, `comment` | mastodon.social 416, mas.to 582, mastodon.art 1497 | живі | частина доменів замаскована зірочками — зіставляти за SHA-256 у `digest`; ліміт 300 запитів на 5 хв |
| Fediseer | [fediseer.com](https://fediseer.com/api/swagger.json) `censures_given` з `reasons_csv` | JSON | за вибором | живий | осуди від серверів, причини вільним текстом (є «neonazi», «fascism», «tankies», «russian bot farm») |

- Закрито: Oliphant (останнє оновлення 16.04.2026), RapidBlock (домен припаркований, репозиторій зник). Списку
  «Pardonable» у Seirdy немає. На git.sr.ht без входу закрито лише перегляд журналу; новішої версії списків там немає.
- Покриття: нацизм — категорія Garden Fence, мітки IFTAS `hate-speech` і `tvec`; цькування й тролі — IFTAS
  `online-harassment`, `troll`, `brigading`, категорія Garden Fence. Tankie-серверів (lemmygrad.ml, hexbear.net) у
  зведених списках майже немає; їх осуджують у Fediseer (lemmygrad.ml — 11 серверів, 4 з причиною «tankies»).
- Готового списку московських серверів немає. IFTAS має лише `disinformation` і `cib` без країни; деякі сервери
  пишуть у коментарях «Russian propaganda». Каталоги: FediDB віддає `location.country` (часто порожнє, фільтра за
  країною немає); API instances.social тепер вимагає токен; the-federation.info віддавав 502. Найнадійніше джерело —
  сам сервер: `/api/v2/instance` віддає `languages`.
- Формати: CSV Mastodon читати за назвами стовпців, `#` у заголовку необов'язковий, поля в лапках за RFC 4180;
  `severity` — `suspend` (повністю) або `silence` (приховати). Канарки `*.invalid` і рядок-пастку Seirdy
  («000delete.this.line…») пропускати. FIRES ([fires.1sland.social](https://fires.1sland.social/datasets), JSON-LD)
  уже віддзеркалює IFTAS, Garden Fence, The Bad Space і Seirdy.
- Теґ #FediBlock: стрічка `GET /api/v1/timelines/tag/fediblock?limit=40` на mastodon.social і mas.to відповідає без
  входу (40 дописів за 22.11–05.12.2026 з 33 серверів, переважно англійською; 26 із них називають щось схоже на
  домен, але серед того й посилання); infosec.exchange вимагає входу (422). Дописи — вільний текст, без стовпців і
  сили блокування; писати з теґом може будь-хто.

## Іноземні платформи для донатів (перевірено 5 грудня 2026)

- [Ko-fi](https://apis.io/asyncapis/ko-fi/ko-fi-asyncapi/): вебхук із `verification_token`; `Donation`, `Subscription`
  та інші; поля `message`, `is_subscription_payment`, `tier_name`; кінця підписки не повідомляє.
- [Patreon](https://docs.patreon.com/): власний клієнт творця, вебхуки `members:*` і `members:pledge:*` з підписом
  `X-Patreon-Signature`; повідомлення від патрона немає; глядач може ввійти через OAuth `identity.memberships`.
- [Buy Me a Coffee](https://help.buymeacoffee.com/en/articles/15743173-how-to-setup-and-use-buy-me-a-coffee-webhooks):
  16 подій (донати, членство, регулярні донати), підпис HMAC-SHA256.
- Open Collective: GraphQL з `Personal-Token`, вебхуки. GitHub Sponsors: вебхук `sponsorship`, з України отримувати не
  можна. StreamElements: вебсокет. Streamlabs: до схвалення застосунок можуть авторизувати лише 10 людей.
- Stripe: України немає серед країн ([global](https://stripe.com/global)); Payment Links передають
  `client_reference_id` у `checkout.session.completed`. PayPal для особистих акаунтів України — до 31.12.2026.
  Liberapay — лише публічний `patrons/public.json`. Tipeee і Throne відкритого API не мають.
- monobank для волонтера: особистий токен не звужується до однієї банки; корпоративний API (право `j` з `sendIds`)
  лише для ФОП чи ТОВ за договором, доступ на 90 днів ([corporate](https://api.monobank.ua/docs/corporate.html)).
  [check.gov.ua](https://check.gov.ua/) показує лише «Квитанція оплачена», без суми й коментаря.

## Плагін RewardsTheater

[RewardsTheater](https://github.com/gottagofaster236/RewardsTheater): C++, GPL-3.0. Форк має лишатися окремим репозиторієм під GPL-3.0 і спілкуватися із сервером через публічний API.

## Сайт каталогу й itch.io (перевірено 19.11.2026)

- Neocities віддає `Access-Control-Allow-Origin: *`, не ставить `X-Frame-Options`, а його CSP не містить `frame-ancestors`, тому сторінки можна вставляти рамкою.
- Заливка на Neocities іде пачками по 25 файлів із паузою, тому каталог для чужих сайтів розбито на 1024 файли, а не на файл для кожної зі 14 тисяч ігор.
- `https://автор.itch.io/гра/data.json` без ключа дає назву, авторів, теґи, ціну й обкладинку з `img.itch.zone`. Опис береться з `og:description` сторінки.
- На сторінці DmC: Devil May Cry на KULI вказано: «Українізатор з російської від b-y», «Переклад з російської».

## Особливості тестування

- Chromium у headless-режимі на цьому комп'ютері не отримує кандидатів ICE, тому `web-tests/e2e.mjs` позначає відео як непротестоване. Відео перевірено у вбудованому браузері застосунку.
- `iptables` і `nftables` у цій сесії не змінювали. Застосування правил перевірено лише на імітації системи.
- На комп'ютері перевірки `/etc/caddy/Caddyfile` уже містив інший сайт. Майстер не перезаписує цей файл, а для наявного домену зупиняється.
- H.264 через WebRTC у Firefox показує або відеокарта, або модуль OpenH264, який Mozilla завантажує у вільну хвилину
  після першого запуску, а не тоді, коли він потрібен ([баг 1766638](https://bugzilla.mozilla.org/show_bug.cgi?id=1766638)).
  Firefox із Playwright на комп'ютері без відеокарти (GitHub, 29.12.2026) з'єднується й грає звук, але картинки немає;
  звичайні відео H.264 він грає через FFmpeg системи.

## Кліпи й shoutout Twitch

- `POST /helix/clips`: `clips:edit`, `duration` від 5 до 60 с, відповідь 202 з `id` та `edit_url`, посилання чинне до 24 годин. Стрімер має бути в етері.
- `POST /helix/chat/shoutouts`: `moderator:manage:shoutouts`, 1 раз на 2 хв, тому самому каналу 1 раз на 60 хв, стример має бути в етері.

## Серія переглядів і бали каналу на Twitch (перевірено 21.11.2026)

Офіційна довідка Twitch відкривається лише в браузері зі скриптами; читали у вбудованому браузері застосунку.

- [Channel Points Guide for Viewers](https://help.twitch.tv/s/article/viewer-channel-point-guide) (змінено 2.10.2025),
  таблиця «Channel Points Earn Rates», з приміткою, що числа можуть змінюватися: перегляд +10 за кожні 5 хв; активний
  перегляд +50 за кожні 15 хв (бонус треба натиснути); участь у рейді +250; «Стежити» +300 один раз; **серія 2 етери
  поспіль +300, серія 3 — +350, серія 4 — +400, серія 5 і більше — +450**; перший Cheer за 30 днів +350; перша подарована
  підписка за 30 днів +500. Множник підписника за перегляд: рівень 1 — ×1,2, рівень 2 — ×1,4, рівень 3 — ×2.
  Умова кожної серії в таблиці: етер триває щонайменше 10 хв, і від кінця попереднього етеру минуло щонайменше 30 хв.
- [Watch Streaks](https://help.twitch.tv/s/article/recover-watch-streaks) (змінено 31.08.2026): серія — скільки етерів
  каналу людина подивилася поспіль; лише з входом в обліковий запис і лише на каналах, де ввімкнено бали; у кожного
  каналу своя серія. Пропущений етер обнуляє серію. Віхи зі сповіщенням у чаті — 2, 3, 4 і 5+. Стример може вимкнути
  серії (тоді вони обнуляються). Серію від 3 етерів можна «відновити» протягом 24 год після кінця пропущеного етеру:
  подивитися щонайменше 5 хв запису, кліп чи історію з того етеру або 5 хв наступного живого етеру; відновлення зберігає
  число, але не збільшує його.
- **Чого в довідці немає:** скільки хвилин людина має дивитися етер, щоб він зарахувався в серію (сказано лише про 5 хв
  для відновлення), і окремої більшої нагороди «кожні 5 етерів» — після 5-го етеру кожен наступний дає ті самі +450.
  Налаштувати розміри нагород стример на Twitch не може, лише вимкнути серії.
- Попередній запис у нотатках передачі роботи («офіційна довідка чисел не наводить») уже неточний: стаття для глядачів
  наводить усі числа таблицею.

Рішення в SyrnykCast (В-501, В-502): типові нагороди як на Twitch (+300, +50 за кожен наступний етер, не більше +450),
етер від 10 хв, перерва від 30 хв; зарахування після 5 хв перегляду (як для відновлення на Twitch). Віха «кожен 5-й
етер поспіль» з додатковими +500 — побажання власника, на Twitch такої немає; 0 її вимикає. Відновлення серії переглядом
запису не зроблено: записи етерів (В-708) з'явилися пізніше, і перегляд запису серію не зараховує.

## Кодувальники FFmpeg на двох комп'ютерах (перевірено 21.11.2026)

Перший комп'ютер: старша відеокарта NVIDIA, драйвер 580, FFmpeg 9.0. Другий: новіша відеокарта NVIDIA (драйвер 620)
і вбудована графіка AMD (Mesa 26.3, `renderD128`; NVIDIA — `renderD129`), FFmpeg 9.1.

- `scale_cuda` (масштабування на NVIDIA): з драйвером 580 падає (`CUDA_ERROR_UNSUPPORTED_PTX_VERSION`, у FFmpeg
  «Invalid argument»), з драйвером 620 працює. Шлях NVDEC → `scale_cuda` → NVENC дає ту саму швидкість, що й через
  процесор, але процесор зайнятий на 3 % замість 60 % (4K60 у чотири якості).
- Vulkan Video: на старшій відеокарті з драйвером 580 `h264_vulkan` і `hevc_vulkan` працюють, `av1_vulkan` — ні («Device does
  not support encoding av1!»). `h264_vulkan` з `-profile:v constrained_baseline` чи `main` на цьому драйвері падає
  («Unable to get feedback for H.264 units»), без профілю дає High. На ноутбуці `h264_vulkan` робить якості сервера.
- Швидкість у 1080p60 на старшій відеокарті (пробна картинка `testsrc2`, без `-re`, 3 с): `h264_nvenc` 226 кадрів/с (3,8×),
  `hevc_nvenc` 276, `h264_vulkan` 333 (5,6×), `hevc_vulkan` 326, `libx264` veryfast 79 (1,3×), `libx265` ultrafast
  17, `libaom-av1` realtime cpu-used 8 — 15, `libvpx` realtime — 22, `libvpx-vp9` realtime row-mt — 43.
- Межа одночасних кодувань NVENC: драйвер 580 — 8, драйвер 620 — 12 (13-те: «incompatible client key»).
- `nvenc` пише «Width … exceeds …» і «Codec not supported» лише на рівнях `warning`/`verbose`; з `-loglevel error`
  видно тільки «No capable devices found», тому пояснення збою спирається ще й на назву кодувальника.
- VA-API через `libva-nvidia-driver` лише декодує; для кодування VA-API бере вузол не NVIDIA.

## Кліпи й етер на інших платформах (перевірено 22.11.2026, В-541, В-542)

Що кажуть першоджерела:

| Платформа | Заливання відео з програми | Етер з OBS чи нашого пересилача | Чат |
|---|---|---|---|
| YouTube | `videos.insert`, відновлюване заливання; «1 unit in the Video Uploads quota bucket», типово 100 заливань на день; до 256 ГБ; «Videos uploaded from unverified API projects are not restricted to private viewing mode» ([videos.insert](https://developers.google.com/youtube/v3/docs/videos/insert), [квоти](https://developers.google.com/youtube/v3/determine_quota_cost)) | уже є (В-483) | уже є |
| PeerTube | OAuth: `GET /api/v1/oauth-clients/local`, потім `POST /api/v1/users/token` з `grant_type=password`, далі `Authorization: Bearer` ([REST, початок](https://docs.joinpeertube.org/api/rest-getting-started)); заливання `POST /api/v1/videos/upload` або відновлюване `/api/v1/videos/upload-resumable` (опис у [довіднику REST](https://docs.joinpeertube.org/api-rest-reference.html), не перечитано повністю) | RTMP з OBS, «Permanent/recurring live: … replays will be separate videos» ([документація](https://docs.joinpeertube.org/use/create-upload-video)); RTMPS сторінка не згадує | лише з додатком [peertube-plugin-livechat](https://johnxlivingston.github.io/peertube-plugin-livechat/intro) (XMPP, Prosody), його ставить адміністратор сервера PeerTube |
| Odysee | офіційного API для заливання не знайдено; довідка LBRY описує лише застосунок і сайт; автоматизація — через демон `lbrynet` із власним гаманцем (лише обговорення спільноти, без відповіді) | сервер і ключ RTMP показує сам Odysee після створення етеру ([довідка](https://help.odysee.tv/category-livestreaming/streamingdestination/)); вимоги щодо кредитів у довідці немає, сторонній посібник 2023 року згадує 50 LBC (не підтверджено); «there's no option to automatically publish livestream replays» | є на сайті Odysee |
| Twitch | заливання відео в Helix немає: у розділі Videos лише «Get Videos» і «Delete Videos» | уже є (В-483) | уже є |

Twitch натомість сам робить кліпи: `POST /helix/clips` — «Creates a clip from the broadcaster's stream», лише поки
канал у прямому етері, дозвіл `clips:edit`, тривалість 5–60 с (типово 30); `POST /helix/videos/clips` — кліп із
запису (VOD) за `vod_id` і `vod_offset`, дозвіл `editor:manage:clips` або `channel:manage:clips`
([довідник Clips](https://dev.twitch.tv/docs/api/reference/clips)).

Висновки для SyrnykCast:

1. **PeerTube — найкраще місце і для кліпів, і для запису етерів.** Відкритий API, свій сервер або сервер друзів,
   жодних квот. Постійний етер зберігає кожен запис окремим відео.
   Пересилач SyrnykCast уже вміє RTMP, тож PeerTube стане ще одним напрямком пересилання. Чат PeerTube працює лише з
   додатком livechat; міст до нього (XMPP) — окрема робота.
2. **YouTube — кліпи можна заливати.** 100 на день вистачає з запасом; відео з неперевіреного застосунку більше не
   стають приватними примусово. Потрібен дозвіл `youtube.upload` (каналу, а не бота) і застосунок Google у стані
   «In production», інакше доступ зникає через 7 днів (так само, як для бота, [посібник](guide/platforms/youtube.uk.md)).
3. **Twitch — заливати не можна**, але коли етер іде й на Twitch, сайт може попросити Twitch зробити його власний кліп
   того самого моменту (`clips:edit`, до 60 с). Кліп тоді живе на Twitch, а не на нашому диску.
4. **Odysee — етер можна** (звичайний RTMP: сервер і ключ із його сторінки), **заливати кліпи — поки ні**: без
   офіційного API лишається демон `lbrynet` з гаманцем LBC на сервері; це важко й ризиковано. Повернутися, коли
   Odysee опублікує API.
5. **Економія диска.** Кліп лишається на сервері, доки всі вибрані платформи не підтвердять заливання; далі власник
   вибирає, чи тримати свою копію. Показати чужий плеєр на сайті не можна без послаблення CSP (`frame-src`), тому
   картка кліпу без своєї копії веде посиланням на платформу. Це рішення власника.
6. Спершу потрібні самі кліпи ([CLIPS.md](CLIPS.uk.md)): кільцевий буфер у ретрансляторі, вирізання без перекодування.

## Звук застосунків, доріжка VOD і розмиття в OBS (перевірено 23.11.2026, В-552, В-553, В-555)

Прочитано у вихідних кодах і перевірено в справжньому OBS 33.0.3 (OBS-Legacy) на Xvfb з тимчасовими налаштуваннями
(`scripts/obs-studio-check.sh` у репозиторії RustTheater):

1. **Доріжки.** Кожне джерело зі звуком має маску з шести доріжок (`obs_source_set_audio_mixers`, як «Розширені
   властивості аудіо»). Етер бере одну доріжку, запис VOD — іншу.
2. **«Доріжка VOD Twitch»** — у профілі OBS: розширений режим — `[AdvOut] VodTrackEnabled`, `VodTrackIndex` (типово 2),
   простий — `[SimpleOutput] VodTrackEnabled` і завжди доріжка 2. OBS надсилає її лише сервісу «Twitch»
   (`ServiceSupportsVodTrack`) і не надсилає зовсім, якщо вона збігається з доріжкою етеру (`VodTrackMixerIdx`,
   `frontend/utility/AdvancedOutput.cpp`). Зміна діє з наступного запуску етеру. Запис у профіль через
   `obs_frontend_get_profile_config` + `config_save_safe` перевірено.
3. **Звук окремих застосунків** — плагін obs-pipewire-audio-capture 1.2.2, джерело `pipewire_audio_application_capture`:
   `CaptureMode` 1 (кілька застосунків), `ExceptApp` («усі, крім вибраних»), масив `apps` із `value`, назви — з
   `application.process.binary` (`spotify`). Список застосунків, що зараз зі звуком, дає властивість `AppToAdd`
   екземпляра джерела. Звук стільниці (`pulse_output_capture`) містить усі застосунки, тому RustTheater прибирає його
   з чистих доріжок, а своє джерело «усі, крім вибраних і OBS» ставить на них (канал виводу 10–63). Джерело поза
   сценою й каналом OBS одразу видаляє — модуль тримає на нього посилання.
4. **YouTube без музики** вимагає окремої доріжки: етер SyrnykCast і його пересилання (В-483) мають одну доріжку. У
   obs-multi-rtmp 0.8.0.0 кожна ціль має свою доріжку мікшера (`mixerId`, з 0), власну доріжку VOD
   (`audioTracks` з `output_track` 1) і сцену замість програми (`scene` у налаштуваннях відео); файл
   `obs-multi-rtmp.json` у теці профілю, з BOM.
5. **Розмиття лише для Twitch і YouTube.** Основний вихід OBS завжди показує програму. Тому розмиття — фільтр
   Composite Blur (`obs_composite_blur`, ключ `radius`) на окремій сцені «RustTheater · Twitch і YouTube», у яку
   RustTheater вкладає поточну програму після кожної зміни сцени. Цю сцену показують цілі obs-multi-rtmp; щоб Twitch
   був розмитим, а SyrnykCast ні, Twitch має йти через ціль obs-multi-rtmp, а основний вихід — на SyrnykCast.
6. **«Кінозал».** `GET /api/v1/cinema` відкритий, `now.title` — фільм, що йде; RustTheater питає раз на 15 с.
7. **Завантаження нової збірки без встановлення.** OBS 33 спершу шукає модулі в `$OBS_PLUGINS_PATH/<модуль>/<модуль>.so`,
   а потім у системній теці (`plugin-manager/PluginModuleLoader_Linux.cpp`); модуль з тією самою назвою вдруге не
   вантажиться.
8. «Number of memory leaks: 1» при закритті такого OBS є й без нового коду (встановлена версія без дій).

Не перевірено: справжній етер на Twitch і YouTube, запис VOD, звук Spotify на чистій доріжці на слух.

## GIF-сервіси (перевірено 25.11.2026, В-591)

Чому розробники вільних програм переходять на KLIPY і не радять Tenor:

1. **Tenor більше не має API.** Google перестав видавати нові ключі 13.01.2026 і закрив API Tenor 30.06.2026: запити
   повертають помилку. Сайт Tenor і старі посилання `media.tenor.com` працюють, тож GIF Tenor, уже надіслані в чат,
   лишаються, а пошук через Tenor зробити не можна
   ([PC Gamer](https://pcgamer.com/hardware/google-kills-yet-another-api-shutting-out-all-non-google-platforms-from-favoured-gif-database/)).
2. **KLIPY** ([документація](https://klipy.com/docs)): API безплатний; спершу тестовий ключ (за документацією —
   100 запитів на хвилину), робочий ключ — за заявкою на partner.klipy.com. Гроші KLIPY отримує з реклами, яку
   вставляє між результатами пошуку й популярного; запит «Нещодавні» бере `customer_id` — ідентифікатор людини
   у вашій системі. Умови API й політику приватності прочитати не вдалося.
3. **GIPHY** (належить Shutterstock): новий ключ — бета, 100 запитів на годину; робочий ключ — через кабінет
   розробника, де можуть запропонувати платні умови; потрібна позначка «Powered by GIPHY» поруч із результатами
   ([документація](https://developers.giphy.com/docs/api)). Ліміти робочого ключа офіційно не опубліковано.

Висновок для SyrnykCast:

- Власник сайту вибирає сервіс сам: KLIPY типово, GIPHY — на вибір, Tenor — лише для старих посилань (реєстр
  безпечних сайтів В-523 лишає `media.tenor.com`).
- Приватність глядачів: пошук іде через сервер SyrnykCast (`GuardedClient`), щоб сервіс не бачив адрес глядачів;
  замість ідентифікатора людини сервіс отримує випадковий номер, однаковий лише в межах одного сайту; картинки
  GIF — через кеш сервера, як мініатюри посилань (В-461).
- Реклама KLIPY: з'ясувати, чи можна її вимкнути, а якщо ні — прибирати рекламні елементи з результатів або
  показувати їх із позначкою; рішення за власником, коли дійде до коду.

## Панелі «Про канал» на Twitch (зі знімків власника, 25.11.2026, В-571, В-572)

Сторінку довідки Twitch про Markdown (`help.twitch.tv/s/article/markdown-basics`) без JavaScript прочитати не вдалося:
сервер віддає лише заглушку. Зі знімків редактора панелей Twitch у власника:

- Панель: «Назва панелі», «Додати зображення», «Посилання зображення», «Опис зображення доступності», «Опис».
- Опис «Підтримує Markdown (без HTML)»; зображення масштабуються до 320 пікселів завширшки.
- Кнопки «Додати панель тексту або зображення» і «Панель розширень»; панелі стоять сіткою по три в ряд.
- Цілі каналу в шапці: назва цілі, «Залишилось N», число з метою («937/1000 Шанувальники»), смуга прогресу.

Наш редактор має вміти все це й більше (В-572, В-575).

## Картки сайту каталогу ігор для вбудовування (перевірено 25.11.2026, В-577)

Сайт каталогу ігор (окремий проєкт) уже відкриває свої дані для чужих сайтів:

- Кожна картка «Рекомендацій» і «Альбому зборів» має сторінку `card/<картка>.html` і окрему картку для вбудовування
  `embed/card/<картка>.html` (сама картка на прозорому тлі). Готовий код вставки — у коментарях сторінок.
- Відкриті JSON сервісу сайту: `…/updates.json?t=drives` (нові збори на військо), `…/games.json` (ігри з етерів);
  ті самі теми — у стрічках RSS і Atom.
- Суми зборів є лише всередині SVG прогресу (`…/jar/<id>.svg`), окремого JSON із сумами немає (етап 5ж).

Шлях без послаблення CSP: сервер SyrnykCast читає ці дані через `GuardedClient` і малює картки сам; для сум зборів
краще додати JSON на сайті каталогу, ніж розбирати SVG. Зразок для редактора з кнопками над виділеним текстом і
LanguageTool (В-572) — редактор того самого сайту; джерело згадати поруч із кодом.

## Формат записів етерів (В-708, перевірено 6–7 грудня 2026)

Запис робить FFmpeg без перекодування з транспортного потоку, який сервер збирає з кадрів WebRTC. Перевірено два
формати на стисненому в часі п'ятигодинному записі (картинка 160×90, 780 МБ) через сервер із підтримкою діапазонів
HTTP, у Chromium 158 і Firefox 159 від Playwright:

- **Один фрагментований MP4** (`-movflags +frag_keyframe+empty_moov+default_base_moof`, індекс фрагментів у кінці):
  переживає збій, але Chromium перед показом прочитав увесь файл (788 МБ), а Firefox показав тривалість 234 с
  замість 18 000 і не перемотав далі. Не годиться.
- **Частини по кілька хвилин** (`-f segment -segment_format mp4 -segment_format_options movflags=+faststart`,
  список `parts.csv` з початком і кінцем кожної частини): кожна частина — звичайний MP4 з індексом на початку,
  який FFmpeg переписує на місці, без другої копії. Збій втрачає лише частину, що записувалася. Сторінка записів
  грає частини одна за одною на одній шкалі. Вибрано цей формат; частина — 5 хвилин (`PART_SECONDS`).
  Перевірка 7 грудня: стиснений п'ятигодинний запис частинами (60 частин по 5 хв, 787 МБ, 17 999,97 с) сервер
  після запуску сам додав до списку, а сторінка записів перейшла на 4:59:00 у Chromium за 114 мс і у Firefox за
  127 мс; шкала показала «4:59:00 / 5:00:00». Найбільша відповідь сервера — одна частина (13,1 МБ, заголовок
  `Content-Length`), цілого запису браузери не просили.

Розмір: ГБ на годину ≈ кбіт/с × 0,00045 (6000 + 160 кбіт/с — 2,8 ГБ/год). Opus із транспортного потоку FFmpeg
копіює в MP4 без перекодування, і обидва браузери його відтворюють.


## Перемотування прямого етеру: живе вікно (В-733, перевірено 12 грудня 2026)

Питання: чи можна грати частину запису, що ще пишеться, і як плеєру переходити між прямим етером і записом.
Перевірено з FFmpeg n9.1 на комп'ютері перевірки.

- **Незакрита частина MP4 не грає.** Частина з `movflags=+faststart` під час запису складається лише з блоків
  `ftyp`, `free` і `mdat` (розмір `mdat` ще нуль); індекс `moov` FFmpeg пише, коли закриває частину. FFmpeg сам
  таку частину не відкриває («moov atom not found»), браузери — тим паче.
- **Живе вікно — другий вихід того самого FFmpeg.** Мультиплексор `tee` віддає одні й ті самі пакети (скопійовані
  або перекодовані один раз, В-711) двом виходам: частинам запису (`f=segment`, як і раніше: у закритій частині
  блоки `ftyp, moov, free, mdat`) і списку HLS зі шматків фрагментованого MP4 по 2 с (`f=hls`,
  `hls_segment_type=fmp4`, `hls_flags=delete_segments`). Шматок має блоки `styp, sidx, moof, mdat`, які приймає
  `MediaSource` браузера. Обидва виходи на одній шкалі часу: шматок № 12 починається на 24,07 с, частина № 2 —
  на 20,07 с, як і має бути за кроку 2 с і частин по 10 с. Вікно тримає частину, що пишеться, і 2 хв перед нею
  (`window_pieces`: 210 шматків для частин по 5 хв), старі шматки FFmpeg видаляє сам, а теку `live/` сервер
  видаляє, коли запис закінчується. Збій у вікні запису не зупиняє (`onfail=ignore`).
- **Час шматків** сервер бере з блоку `tfdt` першого шматка (годинник доріжки з `mdhd` блоку `init.mp4`) і
  тривалостей `#EXTINF`; кодеки для `MediaSource` — з `avcC` (профіль і рівень H.264) та запису звуку (`Opus`,
  `mp4a`). Розбір — `syrnyk-media/src/live_window.rs`; імена шматків перевіряються за взірцем FFmpeg.
- **Перехід між етером і записом.** Під час перемотування з'єднання WebRTC лишається, але сервер надсилає глядачеві
  лише звук (той самий шлях, що для вкладки у фоні, В-583), а картинка етеру стоїть на паузі й мовчить. Живе
  з'єднання не накопичує пропущеного, тож «Наживо» повертає етер одразу й без додаткової затримки. Запис грає
  окремий `<video>` поверх етеру: закриті частини — звичайними файлами MP4, останні хвилини — через `MediaSource`
  (`ManagedMediaSource` на iPhone).
- **Буфера кліпів у пам'яті (В-119, В-122) у проєкті ще немає** ([CLIPS.md](CLIPS.uk.md) — лише план), тож
  перемотування спирається тільки на запис, а кліп вирізається з запису.

## Чіткіше збільшення: AMD FSR 1 (В-734, перевірено 12 грудня 2026)

- Репозиторій [GPUOpen-Effects/FidelityFX-FSR](https://github.com/GPUOpen-Effects/FidelityFX-FSR), гілка `master`:
  ліцензія MIT у `license.txt`, рядок «Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.»; текст
  стандартний, з умовою зберігати повідомлення про авторство й дозвіл «in all copies or substantial portions».
- Шейдерний код — `ffx-fsr/ffx_fsr1.h` (заголовок «v1.20210629»), з тим самим повідомленням MIT угорі. Назви
  проходів звідти: «[EASU] Edge Adaptive Spatial Upsampling» і «[RCAS] Robust Contrast Adaptive Sharpening».
- EASU бере 12 точок навколо, визначає напрям і силу краю за яскравістю, зважує точки наближенням Lanczos 2,
  розтягнутим уздовж краю, і обмежує результат чотирма найближчими точками, щоб не було ореолів. RCAS підвищує
  різкість за хрестом із п'яти точок і обмежує її так, щоб значення не виходили за межі. Сила різкості — у
  «стопах»: 0 найсильніша, кожен стоп удвічі слабший.
- SyrnykCast не копіює файлів AMD: `web/assets/fsr.js` написано заново мовою GLSL ES 3.0 для WebGL 2 з тими самими
  формулами й константами, тому поруч із кодом і в `THIRD-PARTY-NOTICES.md` лежить повідомлення MIT.
- Без WebGL 2 (старий пристрій, вимкнене апаратне прискорення) плеєр лишає звичайне збільшення браузера.

## Застосунок для Android: Kotlin і Material 3 (В-775…В-779, перевірено 17 грудня 2026)

Питання власника: чи справді застосунок на Kotlin витрачає менше ресурсів телефону, ніж на Tauri, особливо на старому
телефоні з 4 ГіБ пам'яті.

- **Звідки вага Tauri на Android.** Tauri показує весь інтерфейс в Android System WebView. За документацією Google,
  WebView — повний рушій Chromium з окремим процесом рендерера; у їхньому прикладі після кількох виділень процес
  застосунку займав близько 18,9 МБ (PSS), а рендерер — близько 55 МБ
  ([WebView memory](https://developer.android.com/topic/performance/memory/guide/webview-memory)). Застосунок на
  Compose малює список сам і другого процесу не запускає. Наскільки це менше саме для SyrnykCast, покаже лише вимір
  (В-776): обидві збірки ще не міряли.
- **Що таке «швидкий запуск».** Android vitals вважає запуск надмірним, якщо холодний триває 5 с і довше, теплий —
  2 с, гарячий — 1,5 с; міряють час до першого кадру (TTID)
  ([Android vitals](https://developer.android.com/google/play/vitals/launch-time),
  [Launch time](https://developer.android.com/topic/performance/launch-time)).
- **Поради Google для слабких телефонів** ([Android Go: startup](https://developer.android.com/guide/topics/androidgo/optimize-startup)):
  Baseline Profiles — близько 30 % швидший код із першого запуску; нічого важкого в `Application` під час запуску;
  роботу — з головного потоку; StrictMode для пошуку блокувань; уникати синхронних викликів binder. Операції
  довші за 20 мс у трасі запуску варто розбирати
  ([аналіз запуску](https://developer.android.com/topic/performance/appstartup/analysis-optimization)). Вимір —
  Macrobenchmark ([codelab](https://developer.android.com/codelabs/android-macrobenchmark-inspect)).
- **Material 3 у Compose** ([Material Design 3 in Compose](https://developer.android.com/develop/ui/compose/designsystems/material3)):
  `MaterialTheme` із трьох частин (`colorScheme`, `typography`, `shapes`); динамічні кольори з шпалер — на Android 12
  і новіших, для старіших потрібні власні світла й темна схеми; готові компоненти вже беруть правильні ролі
  кольорів. Архітектура — за [рекомендаціями Google](https://developer.android.com/topic/architecture/recommendations):
  стан екрана в `ViewModel`, однонапрямлений потік даних.
- **Відео без браузерного рушія.** Етер SyrnykCast іде глядачеві через WebRTC (WHEP, `/whep`), живого HLS немає. Без
  WebView для цього потрібна нативна бібліотека WebRTC (libwebrtc, C++ від Google; її ж використовує Chrome). Готова
  збірка для Android — [GetStream webrtc-android](https://github.com/GetStream/webrtc-android)
  (`io.getstream:stream-webrtc-android`, Apache-2.0; сам WebRTC — BSD). Перший крок без власного плеєра: нативні список,
  огляд і сповіщення, а сторінка каналу — у системному рушії, як зараз.
- **Чому без ядра на Rust.** Логіки клієнта небагато (адреси, запити `/api/v1/status`, розбір JSON), і на Kotlin вона
  простіша за міст UniFFI/NDK: менше коду, менше бібліотек `.so` для кожного процесора, швидше збирання. Rust має сенс
  лише для одного виміряного вузького місця (В-775) і, можливо, для криптографії Lystuvalka (В-779, питання власнику).
- **Що тут не перевірено.** Android SDK у середовищі агента немає, а встановити його можна лише прийнявши ліцензію Google
  (рішення власника); Google Maven (`dl.google.com`) звідси недоступний. Тож тут збирається й тестується лише модуль на
  чистому Kotlin для JVM; модуль Android збирає власник.

## Погана мережа в глядача (В-22, перевірено 29 грудня 2026)

Виміряно `web-tests/bad-network.mjs`: сервер, пробний етер 720p (2,5 Мбіт/с) з якостями сервера 480p і 240p та глядач у
Chromium, чиї пакети йдуть через зіпсовану мережу. Кожен рядок — 35–55 с; «домислено» — звук, який браузер вигадав
замість загубленого (чути як тріск).

| Мережа | До змін | Після |
|---|---|---|
| губить 5 %, затримка 60–80 мс | 240p, 3 зупинки (0,8 с), домислено 2,0 с | 720p, 1 зупинка (0,2 с), домислено 0,9 с |
| губить 10 %, затримка 25 мс | 240p, 14 зупинок (3,9 с), домислено 4,8 с | 720p, 2–4 зупинки (0,5–1,2 с), домислено 2,2–2,8 с |
| пропускає 1,8 Мбіт/с | 4 с зупинки, далі 240p | 4 с зупинки, далі 480p |
| пропускає 0,7 Мбіт/с | 240p, що пів хвилини зупинка на 4 с | 240p, спроби за 1, 2, 4 і 8 хв |

- За випадкових втрат легша якість не допомагає: на 240p за 10 % втрат зупинок було стільки ж, скільки на 720p.
  Допомагає запас у 200 мс (`jitterBufferTarget`): за тих самих 10 % на 720p зупинок не лишилося.
- Chromium не просить загублений звук удруге. Зате він сам пропонує RED (RFC 2198), і бібліотека str0m уміє вмикати його
  для кожного глядача окремо, без нової домовленості. Сервер вмикає його після двох звітів із втратами від 1 % (звіт про
  звук надходить що 5 с) і вимикає після спокійної хвилини, тож перші 10–15 с звук ще домислюється.
- Firefox, Safari й мобільні мережі не перевірено. Браузер, який не пропонує RED, отримує звук, як раніше.
- **Дорогою від OBS до сервера.** OBS не пропонує RTX (окремого потоку для пакетів, надісланих удруге): на прохання він
  шле [той самий пакет ще раз](https://github.com/obsproject/obs-studio/discussions/10568). Бібліотека str0m без RTX не
  просить нічого, тож кожен загублений пакет коштував глядачам кадру, а решта кадрів до ключового показувала зіпсоване.
  Тепер сервер просить сам: за 10 % втрат доходять усі 300 кадрів із 300 замість 210 і весь звук (тест
  `crates/syrnyk-media/tests/lost_from_obs.rs`, де пробна програма повторює пакети, як OBS). Заразом виправлено порядок:
  кадр, який прийшов удруге й тому запізнився, більше не йде глядачам після наступного.
- **Початок здалеку (31 грудня 2026).** Chromium перевіряє шлях до сервера запитами що приблизно 50 мс, а після трьох
  мовчить близько секунди. Якщо до сервера й назад понад 100 мс, усі три йдуть до першої відповіді, тож обраний шлях
  браузер називає лише четвертим, хоча шифроване рукостискання вже почав. Бібліотека str0m у режимі ICE-lite до того не
  надсилає нічого. Сервер відповідає одразу тим шляхом, яким прийшло рукостискання: за 150 мс до сервера й назад від
  першої відповіді на перевірку до готового з'єднання 0,3 с замість 1,4. Firefox, Safari й мобільні мережі не виміряно.
- **Коли браузер не має ключового кадру (1 січня 2027).** Chromium просить його через 0,2 с і просить далі; OBS не
  відповідає. Пакет, загублений раніше за перший отриманий, браузер не просить ніколи. Гірше те, що розмір та інші
  параметри відео (SPS і PPS) їдуть одним маленьким пакетом перед картинкою: коли картинка приходить першою, Chromium
  викидає її («No PPS with id 0 received» у його журналі) і більше не просить. Коли губиться 10 %, а ключовий кадр іде
  раз на 8 с, 6 глядачів із 56 чекали першу картинку понад 3 с, а трьом із них сторінка за 8 с вмикала запасний шлях,
  наче їхній браузер не має декодера. Тепер ретранслятор відповідає сам, кадрами від останнього ключового, і шле
  параметри двічі: найдовше чекання з 56 — 1,9 с. Після 4 с без мережі картинка вертається за 0,15–0,2 с замість 2–8.
  Chromium приймає кадри з давнішим часом, ніж уже показав, швидко показує їх один за одним і за 1–2 с знову наживо.
  Firefox і Safari не виміряно.
- Чи відповідає OBS на прохання повторити звук, зі справжнім OBS не перевірено. Програма, яка не вміє повторювати, лишає
  прохання без відповіді, і все йде, як раніше.
