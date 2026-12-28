// Explanations of technical words for newcomers (requirement В-496). A known
// word gets a dotted underline and a light tint; hovering it, focusing it with the keyboard or
// tapping it shows a short explanation. The first appearance in each card is marked, so the text
// stays readable. No dependencies; positions are set through the CSSOM, which the strict CSP
// allows.

/**
 * The dictionary. `forms` are spellings shared by both languages (acronyms and names); `uk` and
 * `en` hold the word forms of that language and the explanation. A new technical word in the
 * interface or the guides comes here first, in both languages (project rule, CLAUDE.md).
 */
export const TERMS = [
  {
    id: 'vps', forms: ['VPS'],
    uk: { forms: [], text: 'VPS (віртуальний приватний сервер) — комп\'ютер, який орендують у хостинг-компанії. Він стоїть у дата-центрі, працює цілодобово й має постійну IP-адресу; керують ним через інтернет за SSH. Відеокарти в ньому зазвичай немає.' },
    en: { forms: [], text: 'VPS (virtual private server) — a computer rented from a hosting company. It runs around the clock in a data centre, has a permanent IP address and is managed over the internet through SSH. It usually has no graphics card.' },
  },
  {
    id: 'domain', forms: [],
    uk: { forms: ['домен', 'домену', 'домени', 'доменів', 'доменом', 'домені', 'доменах', 'доменами'], text: 'Домен — назва сайту, яку вводять у браузері, наприклад stream.example.ua. Його купують у реєстратора доменів, а в записах DNS вказують IP-адресу сервера.' },
    en: { forms: ['domain', 'domains', 'domain name'], text: 'Domain — the site name typed in a browser, such as stream.example.ua. It is bought from a domain registrar; its DNS records point to the server\'s IP address.' },
  },
  {
    id: 'dbip', forms: ['DB-IP'],
    uk: { forms: [], text: 'DB-IP — вільна база, що каже, у якій країні IP-адреса. Сайт сам завантажує її копію раз на місяць і шукає країну в себе, нікому не передаючи адрес відвідувачів.' },
    en: { forms: [], text: 'DB-IP — a free database that tells which country an IP address is in. The site downloads its own copy once a month and looks countries up locally, sending visitors\' addresses nowhere.' },
  },
  {
    id: 'cookie', forms: ['cookie'],
    uk: { forms: [], text: 'Cookie — невеликий запис, який сайт зберігає в браузері відвідувача. Інший браузер чи очищення cookie означає новий запис.' },
    en: { forms: ['cookies'], text: 'Cookie — a small note a site keeps in the visitor\'s browser. Another browser, or clearing cookies, means a new note.' },
  },
  {
    id: 'dns', forms: ['DNS'],
    uk: { forms: [], text: 'DNS — служба, що перетворює домен на IP-адресу сервера. Записи DNS змінюють у панелі реєстратора домену; зміна діє через кілька хвилин, інколи через кілька годин.' },
    en: { forms: [], text: 'DNS — the service that turns a domain into the server\'s IP address. DNS records are changed in the domain registrar\'s panel; a change takes effect within minutes, sometimes hours.' },
  },
  {
    id: 'static-ip', forms: [],
    uk: { forms: ['статична IP-адреса', 'статичну IP-адресу', 'статичної IP-адреси', 'статичною IP-адресою', 'статичній IP-адресі', 'статичні IP-адреси', 'статична адреса', 'статичну адресу', 'статичної адреси'], text: 'Статична IP-адреса — адреса, що ніколи не змінюється. Динамічну адресу провайдер може змінити будь-коли, і тоді домен вказує на чужу. Статичну адресу замовляють у провайдера; у VPS вона є одразу.' },
    en: { forms: ['static IP address', 'static IP addresses', 'static IP', 'static address'], text: 'Static IP address — an address that never changes. A dynamic one may be changed by the provider at any time, and the domain then points to someone else\'s address. A static address is ordered from the provider; a VPS has one from the start.' },
  },
  {
    id: 'ip', forms: [],
    uk: { forms: ['IP-адреса', 'IP-адреси', 'IP-адресу', 'IP-адрес', 'IP-адресою', 'IP-адресі', 'IP-адресами', 'IP-адресах'], text: 'IP-адреса — номер пристрою в мережі, наприклад 203.0.113.7. За ним браузери глядачів знаходять сервер.' },
    en: { forms: ['IP address', 'IP addresses'], text: 'IP address — the number of a device on the network, such as 203.0.113.7. Viewers\' browsers find the server by it.' },
  },
  {
    id: 'cgnat', forms: ['CGNAT'],
    uk: { forms: ['сіра IP-адреса', 'сіру IP-адресу', 'сірої IP-адреси', 'сіра адреса', 'сіру адресу'], text: 'CGNAT («сіра» IP-адреса) — провайдер ділить одну публічну адресу між багатьма абонентами. До сервера за CGNAT з інтернету не під\'єднатися навіть з відкритими портами: потрібна публічна («біла») адреса від провайдера або VPS.' },
    en: { forms: [], text: 'CGNAT — the provider shares one public address among many customers. A server behind CGNAT cannot be reached from the internet even with open ports: it needs a public address from the provider or a VPS.' },
  },
  {
    id: 'dynamic-dns', forms: ['DDNS', 'dynDNS', 'dyndns2'],
    uk: { forms: ['динамічний DNS', 'динамічного DNS', 'динамічним DNS'], text: 'Динамічний DNS — запис домену, який сам оновлюється, коли провайдер видає нову IP-адресу. Так домен завжди вказує на ваш комп\'ютер, навіть без статичної адреси. Потрібна публічна адреса, хай і змінна.' },
    en: { forms: ['dynamic DNS'], text: 'Dynamic DNS — a domain record that updates itself when the provider hands out a new IP address, so the domain always points at your computer even without a static address. It needs a public address, even a changing one.' },
  },
  {
    id: 'cloudflare-tunnel', forms: ['Cloudflare Tunnel', 'cloudflared'],
    uk: { forms: ['тунель Cloudflare', 'тунелю Cloudflare', 'тунелем Cloudflare'], text: 'Cloudflare Tunnel — програма cloudflared сама з\'єднується з серверами Cloudflare, і відвідувачі приходять на сайт через них. Відкривати порти й мати публічну адресу не треба. Cloudflare при цьому розшифровує трафік і бачить IP-адреси відвідувачів і вміст сторінок.' },
    en: { forms: [], text: 'Cloudflare Tunnel — the cloudflared program connects to Cloudflare\'s servers itself, and visitors reach the site through them. No open ports or public address are needed. Cloudflare decrypts the traffic and sees visitors\' IP addresses and the content of pages.' },
  },
  {
    id: 'ai-assistant', forms: [],
    uk: { forms: ['ШІ', 'штучний інтелект', 'штучного інтелекту'], text: 'ШІ (штучний інтелект) — тут чат-помічник, якому описують проблему звичайними словами, а він пояснює, що сталося й що робити. SyrnykCast сам до нього не звертається: опис ви копіюєте й вставляєте куди захочете.' },
    en: { forms: ['AI', 'artificial intelligence'], text: 'AI (artificial intelligence) — here, a chat assistant you describe a problem to in plain words, and it explains what happened and what to do. SyrnykCast never contacts one itself: you copy the description and paste it wherever you like.' },
  },
  {
    id: 'env-var', forms: [],
    uk: { forms: ['змінна середовища', 'змінній середовища', 'змінну середовища', 'змінні середовища'], text: 'Змінна середовища — назва зі значенням, яку програма отримує під час запуску, наприклад TUNNEL_TOKEN. Так секрет не видно в списку запущених програм.' },
    en: { forms: ['environment variable', 'environment variables'], text: 'Environment variable — a name with a value that a program receives when it starts, such as TUNNEL_TOKEN. This keeps a secret out of the list of running programs.' },
  },
  {
    id: 'turn', forms: ['TURN'],
    uk: { forms: [], text: 'TURN — сервер-посередник для WebRTC: пересилає відео, коли браузер і сервер етеру не можуть з\'єднатися напряму. Трафік лишається зашифрованим, але посередник бачить адреси обох сторін.' },
    en: { forms: [], text: 'TURN — a relay server for WebRTC that forwards video when the browser and the stream server cannot connect directly. The traffic stays encrypted, but the relay sees the addresses of both sides.' },
  },
  {
    id: 'wireguard', forms: ['WireGuard'],
    uk: { forms: [], text: 'WireGuard — програма для зашифрованого тунелю між двома комп\'ютерами. Домашній комп\'ютер сам з\'єднується з VPS, і VPS пересилає йому глядачів, хоча вдома немає публічної адреси.' },
    en: { forms: [], text: 'WireGuard — a program for an encrypted tunnel between two computers. The home computer connects to a VPS itself, and the VPS forwards viewers to it even without a public address at home.' },
  },
  {
    id: 'port-forwarding', forms: [],
    uk: { forms: ['переадресація портів', 'переадресацію портів', 'переадресації портів', 'переадресацією портів', 'переадресація порту', 'переадресацію порту'], text: 'Переадресація портів (port forwarding) — правило в роутері: з\'єднання, що приходять з інтернету на вказаний порт, роутер передає комп\'ютеру сервера в домашній мережі. Розділ на сторінці роутера зветься «Port Forwarding», «Virtual Server» або «NAT».' },
    en: { forms: ['port forwarding'], text: 'Port forwarding — a router rule: connections arriving from the internet on a given port are passed to the server computer in the home network. The router page calls the section «Port Forwarding», «Virtual Server» or «NAT».' },
  },
  {
    id: 'router', forms: [],
    uk: { forms: ['роутер', 'роутера', 'роутеру', 'роутері', 'роутером', 'роутери', 'роутерів', 'роутерах', 'маршрутизатор', 'маршрутизатора', 'маршрутизатори'], text: 'Роутер (маршрутизатор) — пристрій, через який комп\'ютери домашньої мережі виходять в інтернет. Щоб глядачі з інтернету дісталися сервера вдома, у роутері налаштовують переадресацію портів.' },
    en: { forms: ['router', 'routers'], text: 'Router — the device that connects a home network to the internet. For viewers to reach a server at home, the router needs port forwarding.' },
  },
  {
    id: 'port', forms: [],
    uk: { forms: ['порт', 'порту', 'порти', 'портів', 'портом', 'порті', 'портах', 'портами'], text: 'Порт — число від 1 до 65535, за яким комп\'ютер визначає, якій програмі передати мережеве з\'єднання: 443 — HTTPS, 8189 — відео SyrnykCast. Порт має бути відкритий у брандмауері комп\'ютера, а вдома ще й переадресований у роутері.' },
    en: { forms: ['port', 'ports'], text: 'Port — a number from 1 to 65535 that tells the computer which program gets a network connection: 443 is HTTPS, 8189 is SyrnykCast video. The port must be open in the computer\'s firewall and, at home, forwarded in the router.' },
  },
  {
    id: 'firewall', forms: [],
    uk: { forms: ['брандмауер', 'брандмауера', 'брандмауеру', 'брандмауері', 'брандмауером', 'firewall'], text: 'Брандмауер (firewall) — програма, що пропускає або блокує мережеві з\'єднання. У Linux це ufw, firewalld або nftables. Порти сайту в ньому мають бути відкриті.' },
    en: { forms: ['firewall', 'firewalls'], text: 'Firewall — the program that lets network connections through or blocks them. On Linux it is ufw, firewalld or nftables. The site\'s ports must be open in it.' },
  },
  {
    id: 'https', forms: ['HTTPS'],
    uk: { forms: [], text: 'HTTPS — шифроване з\'єднання браузера із сайтом, у браузері його позначає замок біля адреси. Для HTTPS потрібен сертифікат; Caddy отримує його сам.' },
    en: { forms: [], text: 'HTTPS — an encrypted connection between the browser and the site, shown by a lock next to the address. It needs a certificate; Caddy obtains one by itself.' },
  },
  {
    id: 'certificate', forms: [],
    uk: { forms: ['сертифікат', 'сертифіката', 'сертифікату', 'сертифікати', 'сертифікатів', 'сертифікатом', 'сертифікаті'], text: 'Сертифікат (TLS) — файл, яким сайт доводить браузеру, що він справжній. Caddy безплатно отримує й оновлює його в Let\'s Encrypt, якщо домен вказує на сервер, а порти 80 і 443 відкриті.' },
    en: { forms: ['certificate', 'certificates'], text: 'Certificate (TLS) — the file by which a site proves to the browser that it is genuine. Caddy obtains and renews it for free from Let\'s Encrypt when the domain points to the server and ports 80 and 443 are open.' },
  },
  {
    id: 'caddy', forms: ['Caddy'],
    uk: { forms: [], text: 'Caddy — вебсервер перед SyrnykCast: приймає з\'єднання HTTPS, сам отримує сертифікат і передає запити сайту.' },
    en: { forms: [], text: 'Caddy — the web server in front of SyrnykCast: it accepts HTTPS connections, obtains the certificate by itself and passes requests to the site.' },
  },
  {
    id: 'whip', forms: ['WHIP'],
    uk: { forms: [], text: 'WHIP — спосіб, яким OBS надсилає відео на сервер через WebRTC. В OBS це служба «WHIP» на сторінці «Трансляція»: адреса сервера й ключ трансляції (Bearer Token).' },
    en: { forms: [], text: 'WHIP — the way OBS sends video to the server over WebRTC. In OBS it is the «WHIP» service on the «Stream» page: the server address and the stream key (Bearer Token).' },
  },
  {
    id: 'whep', forms: ['WHEP'],
    uk: { forms: [], text: 'WHEP — спосіб, яким браузер глядача отримує відео із сервера через WebRTC.' },
    en: { forms: [], text: 'WHEP — the way a viewer\'s browser receives video from the server over WebRTC.' },
  },
  {
    id: 'webrtc', forms: ['WebRTC'],
    uk: { forms: [], text: 'WebRTC — вбудована в браузери технологія передавання відео й звуку в реальному часі. Затримка менша за секунду; відео йде через UDP.' },
    en: { forms: [], text: 'WebRTC — the real-time video and audio technology built into browsers. The delay is under a second; video travels over UDP.' },
  },
  {
    id: 'rtmp', forms: ['RTMP', 'RTMPS'],
    uk: { forms: [], text: 'RTMP — старіший спосіб надсилати відео на Twitch, YouTube та інші платформи. Затримка в глядачів — кілька секунд. RTMPS — те саме із шифруванням.' },
    en: { forms: [], text: 'RTMP — an older way to send video to Twitch, YouTube and other platforms. Viewers see it several seconds late. RTMPS is the same with encryption.' },
  },
  {
    id: 'simulcast', forms: [],
    uk: { forms: ['симулкаст', 'симулкасту', 'симулкастом', 'симулкасті'], text: 'Симулкаст — OBS кодує одне відео одразу в кількох якостях (наприклад, 1080p, 720p і 360p) і надсилає всі разом. Сервер лише передає кожному глядачеві потрібну.' },
    en: { forms: ['simulcast'], text: 'Simulcast — OBS encodes one video in several qualities at once (such as 1080p, 720p and 360p) and sends them together. The server only passes each viewer the one they need.' },
  },
  {
    id: 'bitrate', forms: [],
    uk: { forms: ['бітрейт', 'бітрейту', 'бітрейти', 'бітрейтів', 'бітрейтом', 'бітрейті', 'бітрейтами'], text: 'Бітрейт — обсяг даних, який відео чи звук займає за секунду, у кілобітах (кбіт/с) або мегабітах (Мбіт/с). Більший бітрейт дає чіткіше зображення, але глядачеві потрібен швидший інтернет.' },
    en: { forms: ['bitrate', 'bitrates'], text: 'Bitrate — how much data video or audio takes per second, in kilobits (kbit/s) or megabits (Mbit/s). A higher bitrate gives a sharper picture but needs faster internet on the viewer\'s side.' },
  },
  {
    id: 'encoder', forms: [],
    uk: { forms: ['кодувальник', 'кодувальника', 'кодувальнику', 'кодувальники', 'кодувальників', 'кодувальником', 'кодувальниками'], text: 'Кодувальник — програма або частина відеокарти, що стискає відео в H.264 чи інший формат. Кодувальники відеокарт (NVENC, Quick Sync, VA-API) майже не навантажують процесор; libx264 працює на процесорі.' },
    en: { forms: ['encoder', 'encoders'], text: 'Encoder — a program or a part of the graphics card that compresses video into H.264 or another format. Graphics card encoders (NVENC, Quick Sync, VA-API) barely load the processor; libx264 runs on the processor.' },
  },
  {
    id: 'nvenc', forms: ['NVENC'],
    uk: { forms: [], text: 'NVENC — кодувальник у відеокартах NVIDIA. Стискає відео майже без навантаження на процесор. Драйвери GeForce обмежують кількість одночасних кодувань на комп\'ютер: драйвер 580 — 8, драйвер 620 — 12, старіші — 3 або 5.' },
    en: { forms: [], text: 'NVENC — the encoder in NVIDIA graphics cards. It compresses video with almost no load on the processor. GeForce drivers limit how many encodings run at once per computer: 8 with driver 580, 12 with driver 620, 3 or 5 with older ones.' },
  },
  {
    id: 'vaapi', forms: ['VA-API'],
    uk: { forms: [], text: 'VA-API — спосіб кодувати відео відеокартою AMD або Intel у Linux.' },
    en: { forms: [], text: 'VA-API — the way to encode video with an AMD or Intel graphics card on Linux.' },
  },
  {
    id: 'amf', forms: ['AMF'],
    uk: { forms: [], text: 'AMF — закритий кодувальник відеокарт AMD. На Linux працює лише з пакетом AMD Pro, тому відеокарту AMD зазвичай використовують через VA-API або Vulkan Video.' },
    en: { forms: [], text: 'AMF — the closed encoder of AMD graphics cards. On Linux it works only with the AMD Pro package, so an AMD card is usually used through VA-API or Vulkan Video.' },
  },
  {
    id: 'scale-cuda', forms: ['scale_cuda'],
    uk: { forms: [], text: 'scale_cuda — зменшення кадру відеокартою NVIDIA у FFmpeg. Тоді кадр не повертається в процесор між декодуванням і кодуванням.' },
    en: { forms: [], text: 'scale_cuda — scaling a picture on an NVIDIA graphics card in FFmpeg, so the picture does not go back to the processor between decoding and encoding.' },
  },
  {
    id: 'ssd', forms: ['SSD'],
    uk: { forms: [], text: 'SSD — швидкий диск без рухомих частин. Записує в кілька разів швидше за жорсткий диск і в десятки разів швидше за флешку USB 2.' },
    en: { forms: [], text: 'SSD — a fast disk without moving parts. It writes several times faster than a hard disk and tens of times faster than a USB 2 stick.' },
  },
  {
    id: 'vulkan-video', forms: ['Vulkan Video'],
    uk: { forms: [], text: 'Vulkan Video — відкритий спосіб кодувати відео відеокартою AMD, NVIDIA чи Intel через Vulkan, без закритих бібліотек виробника.' },
    en: { forms: [], text: 'Vulkan Video — an open way to encode video with an AMD, NVIDIA or Intel graphics card through Vulkan, without the maker\'s closed libraries.' },
  },
  {
    id: 'quick-sync', forms: ['Quick Sync'],
    uk: { forms: [], text: 'Quick Sync — кодувальник у процесорах Intel із вбудованою графікою.' },
    en: { forms: [], text: 'Quick Sync — the encoder in Intel processors with built-in graphics.' },
  },
  {
    id: 'libx264', forms: ['libx264'],
    uk: { forms: [], text: 'libx264 — кодувальник H.264 на процесорі. Працює на будь-якому комп\'ютері, але сильно навантажує процесор.' },
    en: { forms: [], text: 'libx264 — an H.264 encoder that runs on the processor. It works on any computer but loads the processor heavily.' },
  },
  {
    id: 'h264', forms: ['H.264'],
    uk: { forms: [], text: 'H.264 (AVC) — найпоширеніший формат стиснення відео. Його відтворюють усі браузери й пристрої.' },
    en: { forms: [], text: 'H.264 (AVC) — the most common video compression format. Every browser and device plays it.' },
  },
  {
    id: 'hevc-av1', forms: ['HEVC', 'H.265', 'AV1'],
    uk: { forms: [], text: 'HEVC (H.265) і AV1 — новіші формати стиснення відео: та сама якість за менший бітрейт, тому вони підходять для 4K і 8K. Їх підтримують не всі браузери й відеокарти.' },
    en: { forms: [], text: 'HEVC (H.265) and AV1 — newer video compression formats: the same quality at a lower bitrate, which suits 4K and 8K. Not every browser and graphics card supports them.' },
  },
  {
    id: 'keyframe', forms: [],
    uk: { forms: ['ключовий кадр', 'ключового кадру', 'ключові кадри', 'ключових кадрів', 'ключовим кадром', 'ключовому кадрі'], text: 'Ключовий кадр — повне зображення, з якого починається декодування відео; між ключовими кадрами передаються лише зміни. Новий глядач бачить картинку з найближчого ключового кадру, тому інтервал між ними ставлять 1–2 с.' },
    en: { forms: ['keyframe', 'keyframes', 'key frame', 'key frames'], text: 'Keyframe — a complete picture that video decoding starts from; between keyframes only changes are sent. A new viewer sees the picture from the next keyframe, so the interval is set to 1–2 s.' },
  },
  {
    id: 'resolution', forms: [],
    uk: { forms: ['роздільність', 'роздільності', 'роздільністю'], text: 'Роздільність — розмір кадру в пікселях, наприклад 1920×1080 (1080p). Більша роздільність дає чіткіше зображення, але потребує більшого бітрейту й навантажує кодувальник.' },
    en: { forms: ['resolution'], text: 'Resolution — the frame size in pixels, such as 1920×1080 (1080p). A higher resolution gives a sharper picture but needs a higher bitrate and loads the encoder more.' },
  },
  {
    id: 'fps', forms: ['fps', 'FPS'],
    uk: { forms: ['кадрів на секунду', 'кадри на секунду', 'кадрів/с'], text: 'Кадри на секунду (fps) — скільки зображень за секунду показує відео: 30 — звичайно, 60 — плавно для ігор. Більше кадрів — більше навантаження на кодувальник і більший бітрейт.' },
    en: { forms: ['frames per second'], text: 'Frames per second (fps) — how many pictures the video shows each second: 30 is usual, 60 is smooth for games. More frames mean more encoder load and a higher bitrate.' },
  },
  {
    id: 'ffmpeg', forms: ['FFmpeg'],
    uk: { forms: [], text: 'FFmpeg — програма для обробки відео й звуку. SyrnykCast запускає її, щоб робити легші якості й перевіряти зображення.' },
    en: { forms: [], text: 'FFmpeg — a program for processing video and audio. SyrnykCast runs it to make lighter qualities and to check images.' },
  },
  {
    id: 'lanczos', forms: ['Lanczos'],
    uk: { forms: [], text: 'Lanczos — спосіб збільшувати чи зменшувати кадр, що зважає на кілька сусідніх точок і лишає краї чіткими. Нових деталей він не додає.' },
    en: { forms: [], text: 'Lanczos — a way to enlarge or shrink a picture that looks at several neighbouring points and keeps edges crisp. It adds no new detail.' },
  },
  {
    id: 'webgl', forms: ['WebGL', 'WebGL 2'],
    uk: { forms: [], text: 'WebGL — спосіб, яким сторінка малює на відеокарті пристрою. Його мають сучасні браузери; на старому пристрої чи з вимкненим прискоренням його може не бути.' },
    en: { forms: [], text: 'WebGL — the way a page draws with the device\'s graphics card. Modern browsers have it; an old device or disabled hardware acceleration may lack it.' },
  },
  {
    id: 'opus', forms: ['Opus'],
    uk: { forms: [], text: 'Opus — формат стиснення звуку, яким користуються браузери у WebRTC. Для етеру досить 96–128 кбіт/с.' },
    en: { forms: [], text: 'Opus — the audio compression format browsers use in WebRTC. 96–128 kbit/s is enough for a stream.' },
  },
  {
    id: 'reencode', forms: [],
    uk: { forms: ['перекодування', 'перекодуванням', 'перекодуванні', 'без перекодування'], text: 'Перекодування — коли відео або звук розпаковують і стискають заново, з іншою роздільною здатністю, кодеком чи бітрейтом. Так файл стає меншим, але це навантажує процесор або відеокарту, а якість не стає кращою за початкову. Без перекодування запис зберігає етер як є.' },
    en: { forms: ['re-encoding', 're-encode'], text: 'Re-encoding — unpacking video or sound and compressing it again with another resolution, codec or bitrate. The file gets smaller, but it loads the processor or the graphics card, and the quality never gets better than the original. Without re-encoding a recording keeps the stream as it is.' },
  },
  {
    id: 'aac', forms: ['AAC'],
    uk: { forms: [], text: 'AAC — поширений формат стиснення звуку. Його приймають Twitch і YouTube, а браузери відтворюють у файлах MP4. 128–160 кбіт/с досить для голосу й музики, 320 кбіт/с — найбільше, що має сенс.' },
    en: { forms: [], text: 'AAC — a common audio compression format. Twitch and YouTube take it, and browsers play it inside MP4 files. 128–160 kbit/s is enough for voice and music; 320 kbit/s is the most that makes sense.' },
  },
  {
    id: 'udp', forms: ['UDP'],
    uk: { forms: [], text: 'UDP — спосіб передавати дані мережею без підтвердження кожного пакета. Він швидкий, тому відео WebRTC іде через UDP. Порт UDP відкривають окремо від TCP.' },
    en: { forms: [], text: 'UDP — a way to send data over the network without confirming each packet. It is fast, so WebRTC video uses it. A UDP port is opened separately from TCP.' },
  },
  {
    id: 'tcp', forms: ['TCP'],
    uk: { forms: [], text: 'TCP — спосіб передавати дані мережею з підтвердженням доставки. Через TCP працюють сторінки сайту, HTTPS і чат.' },
    en: { forms: [], text: 'TCP — a way to send data over the network with confirmed delivery. Site pages, HTTPS and chat use TCP.' },
  },
  {
    id: 'docker', forms: ['Docker'],
    uk: { forms: [], text: 'Docker — програма, що запускає застосунок в ізольованому контейнері разом з усім потрібним для нього. SyrnykCast працює і в Docker, і як звичайна програма.' },
    en: { forms: [], text: 'Docker — a program that runs an application in an isolated container together with everything it needs. SyrnykCast runs both in Docker and as a regular program.' },
  },
  {
    id: 'ssh', forms: ['SSH'],
    uk: { forms: [], text: 'SSH — захищене під\'єднання до командного рядка іншого комп\'ютера, наприклад VPS: команда «ssh користувач@адреса».' },
    en: { forms: [], text: 'SSH — a secure connection to the command line of another computer, such as a VPS: the command «ssh user@address».' },
  },
  {
    id: 'landlock', forms: ['Landlock'],
    uk: { forms: [], text: 'Landlock — механізм ядра Linux, що забороняє програмі доступ до файлів поза дозволеними теками. SyrnykCast вмикає його сам, тож сервер не може прочитати вашу домашню теку.' },
    en: { forms: [], text: 'Landlock — a Linux kernel feature that keeps a program away from files outside the allowed folders. SyrnykCast turns it on by itself, so the server cannot read your home folder.' },
  },
  {
    id: 'oauth', forms: ['OAuth'],
    uk: { forms: [], text: 'OAuth — вхід через інший сервіс (Twitch, Google тощо): сайт отримує дозвіл на певні дії й ніколи не бачить вашого пароля від того сервісу.' },
    en: { forms: [], text: 'OAuth — signing in through another service (Twitch, Google and so on): the site receives permission for certain actions and never sees your password for that service.' },
  },
  {
    id: 'two-factor', forms: ['2FA'],
    uk: { forms: ['другий фактор', 'другого фактора', 'другим фактором'], text: 'Другий фактор (2FA) — додаткова перевірка під час входу: крім пароля, одноразовий код із застосунку на телефоні або ключ безпеки.' },
    en: { forms: ['second factor', 'two-factor'], text: 'Second factor (2FA) — an extra check when signing in: besides the password, a one-time code from a phone app or a security key.' },
  },
  {
    id: 'token', forms: [],
    uk: { forms: ['токен', 'токена', 'токену', 'токени', 'токенів', 'токеном'], text: 'Токен — секретний рядок, що замінює пароль для програм. Хто має токен, може діяти від вашого імені, тому його нікому не показують.' },
    en: { forms: ['token', 'tokens'], text: 'Token — a secret string that replaces a password for programs. Whoever has the token can act on your behalf, so it is never shown to anyone.' },
  },
  {
    id: 'webhook', forms: [],
    uk: { forms: ['вебхук', 'вебхука', 'вебхуки', 'вебхуків', 'вебхуком'], text: 'Вебхук — адреса на вашому сайті, на яку інший сервіс (наприклад, Donatello) сам надсилає повідомлення про подію: донат, підписку тощо.' },
    en: { forms: ['webhook', 'webhooks'], text: 'Webhook — an address on your site where another service (such as Donatello) sends a message about an event by itself: a donation, a subscription and so on.' },
  },
  {
    id: 'watch-streak', forms: [],
    uk: { forms: ['серія переглядів', 'серії переглядів', 'серію переглядів', 'серією переглядів'], text: 'Серія переглядів — скільки етерів каналу глядач подивився поспіль. Кожен наступний етер поспіль дає бали каналу, пропущений етер обнуляє серію. На Twitch це Watch Streaks.' },
    en: { forms: ['watch streak', 'watch streaks'], text: 'Watch streak — how many of the channel\'s streams a viewer watched in a row. Each next stream in a row brings channel points; a missed stream resets the streak. Twitch calls it Watch Streaks.' },
  },
  {
    id: 'milestone', forms: [],
    uk: { forms: ['віха', 'віхи', 'віху', 'віхою', 'віх', 'віхах'], text: 'Віха — етер, на якому серія переглядів досягає заданого кроку, типово кожен 5-й етер поспіль. На віхах глядач отримує додаткові бали.' },
    en: { forms: ['milestone', 'milestones'], text: 'Milestone — the stream at which a watch streak reaches the set step, every 5th stream in a row by default. At milestones the viewer gets extra points.' },
  },
  {
    id: 'stream-key', forms: [],
    uk: { forms: ['ключ етеру', 'ключа етеру', 'ключем етеру', 'ключі етеру', 'ключів етеру'], text: 'Ключ етеру — секретний рядок, за яким платформа (Twitch, YouTube) знає, на який канал іде етер. Хто має ключ, той може вести етер на вашому каналі, тож його не показують нікому. Новий ключ на платформі робить старий недійсним.' },
    en: { forms: ['stream key', 'stream keys'], text: 'Stream key — a secret string by which a platform (Twitch, YouTube) knows which channel a broadcast goes to. Whoever has the key can broadcast on your channel, so it is shown to nobody. A new key on the platform makes the old one invalid.' },
  },
  {
    id: 'ingest', forms: [],
    uk: { forms: ['сервер прийому', 'сервера прийому', 'сервери прийому', 'серверів прийому'], text: 'Сервер прийому — сервер платформи, що приймає етер від OBS чи від SyrnykCast. Twitch має їх у багатьох містах; ближчий дає менше обривів.' },
    en: { forms: ['ingest server', 'ingest servers'], text: 'Ingest server — the platform\'s server that receives the broadcast from OBS or from SyrnykCast. Twitch has them in many cities; a nearer one breaks less often.' },
  },
  {
    id: 'diacritic', forms: [],
    uk: { forms: ['діакритичний знак', 'діакритичного знака', 'діакритичному знаку', 'діакритичні знаки', 'діакритичних знаків', 'діакритичним знаком', 'діакритичними знаками', 'діакритичних знаках'], text: 'Діакритичний знак — позначка над літерою чи під нею: наголос (а́), дві крапки (ü), гачок (č). Комп\'ютер зберігає її окремим символом і показує поверх попередньої літери. Звичайному письму вистачає одного-двох знаків на літеру, а «Zalgo» — текст із десятками знаків на кожній літері, що перекриває сусідні рядки. Сайт лишає не більше двох знаків на літеру.' },
    en: { forms: ['diacritic', 'diacritics', 'diacritical mark', 'diacritical marks'], text: 'Diacritic — a mark above or below a letter: an accent (á), a diaeresis (ü), a caron (č). The computer stores it as a separate character and draws it over the letter before it. Ordinary writing needs one or two per letter; “Zalgo” is text with dozens of marks on every letter that covers the neighbouring lines. The site keeps at most two marks per letter.' },
  },
  {
    id: 'browser-marker', forms: [],
    uk: { forms: ['маркер браузера', 'маркера браузера', 'маркеру браузера', 'маркером браузера', 'маркери браузерів', 'маркерів браузерів'], text: "Маркер браузера — випадкове число, яке сайт записує у файл cookie браузера, коли в ньому вперше входять в акаунт. Це не версія браузера й не «відбиток» пристрою. Сайт зберігає лише його незворотний хеш біля акаунтів, що входили з цього браузера, і тільки для того, щоб забанена людина не повернулася через інший акаунт. Очищення cookie маркер стирає." },
    en: { forms: ['browser marker', 'browser markers'], text: 'Browser marker — a random number the site puts in a browser cookie the first time someone signs in there. It is not the browser version or a device «fingerprint». The site keeps only an irreversible hash of it next to the accounts that signed in from that browser, and only so that a banned person cannot return through another account. Clearing cookies removes the marker.' },
  },
  {
    id: 'snap-guide', forms: [],
    uk: { forms: ['напрямна', 'напрямні', 'напрямних', 'напрямною', 'напрямними'], text: 'Напрямна — тонка рожева лінія в конструкторах значків і сповіщень. Вона з\'являється, коли елемент під час перетягування підходить до краю чи центру сцени або іншого елемента; елемент прилипає до неї й стає рівно без підбирання на око.' },
    en: { forms: ['smart guide', 'smart guides'], text: 'Smart guide — a thin magenta line in the constructors of badges and alerts. It appears when a dragged element comes near an edge or the centre of the stage or of another element; the element snaps to it and lines up without fiddling.' },
  },
  {
    id: 'phishing', forms: [],
    uk: { forms: ['фішинг', 'фішингу', 'фішингове', 'фішингові', 'фішингових'], text: 'Фішинг — підробка відомого сайту, щоб людина сама ввела там пароль чи дані картки. Адреса такого сайту відрізняється від справжньої однією-двома літерами.' },
    en: { forms: ['phishing'], text: 'Phishing — a fake copy of a well-known site made so that people type their password or card details into it. Its address differs from the real one by a letter or two.' },
  },
  {
    id: 'punycode', forms: ['punycode', 'xn--'],
    uk: { forms: [], text: 'Punycode — запис назви сайту з неанглійськими літерами за допомогою коду, що починається з xn--. Так можна сховати літери інших абеток, схожі на латинські.' },
    en: { forms: [], text: 'Punycode — a way to write a site name with non-English letters as code that starts with xn--. It can hide letters of other alphabets that look Latin.' },
  },
  {
    id: 'link-shortener', forms: [],
    uk: { forms: ['скорочувач посилань', 'скорочувачі посилань', 'скорочувачів посилань', 'скорочувача посилань'], text: 'Скорочувач посилань — служба, що замінює довгу адресу короткою, як bit.ly. Справжню адресу з короткої не видно.' },
    en: { forms: ['link shortener', 'link shorteners'], text: 'Link shortener — a service that replaces a long address with a short one, such as bit.ly. The real address cannot be seen from the short one.' },
  },
  {
    id: 'trusted-domain', forms: [],
    uk: { forms: ['довірений домен', 'довірені домени', 'довіреного домену', 'довірених доменів', 'довіреному домену', 'довіреним доменом'], text: 'Довірений домен — домен, посилання на який відкриваються одразу, без великого попередження. Людина позначає його сама прапорцем «Довіряти…» на попередженні; список зберігається лише в її браузері й нікуди не надсилається.' },
    en: { forms: ['trusted domain', 'trusted domains'], text: 'Trusted domain — a domain whose links open at once, without the big warning. A person marks it with the box «Trust…» on the warning; the list is kept in their browser only and is sent nowhere.' },
  },
  {
    id: 'blocked-site-list', forms: [],
    uk: { forms: ['перелік заблокованих сайтів', 'переліку заблокованих сайтів', 'переліком заблокованих сайтів'], text: 'Перелік заблокованих сайтів — список сайтів на цій самій програмі, які заважали багатьом людям, наприклад ботом, що засипає чати посиланнями. Його веде проєкт, і він оновлюється лише разом із програмою. Посилання на ці сайти не відкриваються, і вимкнути перелік не можна.' },
    en: { forms: ['list of blocked sites', 'blocked site list'], text: 'List of blocked sites — sites running the same program that bothered many people, for example with a bot that floods chats with links. The project keeps it, and it changes only with a new version of the program. Links to these sites do not open, and the list cannot be switched off.' },
  },
  {
    id: 'fund-goal', forms: [],
    uk: { forms: ['ціль збору', 'цілі збору', 'ціллю збору', 'цілей збору', 'Ціль збору'], text: 'Ціль збору — сума у валюті сайту, яку стример хоче зібрати донатами. Глядачі бачать, скільки вже зібрано; коли суму досягнуто, наліпки й емоджі стримера стають безплатними для всіх.' },
    en: { forms: ['fundraising goal', 'fundraising goals', 'Fundraising goal'], text: 'Fundraising goal — a sum in the site\'s currency that the streamer wants to raise with donations. Viewers see how much is raised; once the sum is reached, the streamer\'s stickers and emoji become free for everyone.' },
  },
  {
    id: 'site-currency', forms: [],
    uk: { forms: ['валюта сайту', 'валюти сайту', 'валюту сайту', 'валютою сайту', 'валюті сайту', 'валюта каналу', 'валюти каналу', 'валюту каналу', 'валютою каналу', 'валюті каналу'], text: 'Валюта сайту — власні гроші сайту з назвою, яку дає стример (наприклад, «монети»). Глядач отримує їх за донат зі своїм кодом за курсом стримера й платить ними за підписку й наліпки.' },
    en: { forms: ['site currency', 'site\'s currency', 'channel currency', 'channel\'s currency'], text: 'Site currency — the site\'s own money with a name the streamer chooses (such as «coins»). A viewer gets it for a donation with their code at the streamer\'s rate and pays with it for a subscription and stickers.' },
  },
  {
    id: 'sticker-pack', forms: [],
    uk: { forms: ['стікерпак', 'стікерпаки', 'стікерпаків', 'стікерпаком', 'стікерпаку'], text: 'Стікерпак (пакунок) — набір наліпок чи емоджі під однією назвою. Передплатник створює власні, ділиться ними й додає собі чужі.' },
    en: { forms: ['sticker pack', 'sticker packs'], text: 'Sticker pack — a named set of stickers or emoji. A subscriber makes their own, shares them and adds other people\'s.' },
  },
];
/**
 * Text inside these is never marked: controls (a term in a button or a fold-out's title would take
 * the click meant for the control), links, code, user messages and the tip itself.
 */
const SKIP = 'script, style, textarea, input, select, option, button, summary, a, code, pre, kbd, svg, .term, .term-tip, .msg, [data-no-terms]';
/** Each card explains a word once: further appearances in it stay plain. */
const SCOPE = 'section.card, details, .card';
const TIP_ID = 'term-tip';
const GAP = 6;
const EDGE = 8;

const capitalised = (form) => form.charAt(0).toLocaleUpperCase() + form.slice(1);
const escaped = (form) => form.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

let matcher;
/** One pattern for every form, longest first, so «статичну IP-адресу» wins over «IP-адресу». */
function getMatcher() {
  if (matcher) return matcher;
  const byForm = new Map();
  const add = (form, term) => {
    for (const variant of new Set([form, capitalised(form)])) if (!byForm.has(variant)) byForm.set(variant, { term });
  };
  for (const term of TERMS) {
    for (const form of [...term.forms, ...term.uk.forms, ...term.en.forms]) add(form, term);
  }
  const forms = [...byForm.keys()].sort((a, b) => b.length - a.length).map(escaped);
  // Letters of any alphabet around the match mean it is part of a longer word.
  matcher = { byForm, pattern: new RegExp(`(?<![\\p{L}\\p{N}_-])(?:${forms.join('|')})(?![\\p{L}\\p{N}_])`, 'gu') };
  return matcher;
}

/**
 * The explanation follows the language of the text around the word: «Bearer Token (ключ
 * трансляції)» is explained in Ukrainian. Text without words of either language takes the page's.
 */
function languageOf(text) {
  if (/[Ѐ-ӿ]/.test(text)) return 'uk';
  if (/[a-z]{3}/i.test(text.replace(getMatcher().pattern, ''))) return 'en';
  return document.documentElement.lang.startsWith('en') ? 'en' : 'uk';
}

/** The explanation of one marked word. */
export function explanation(id, language) {
  const term = TERMS.find((entry) => entry.id === id);
  return term ? term[language === 'en' ? 'en' : 'uk'].text : '';
}

/**
 * Marks the first appearance of each known word in every card under `root`; text outside any
 * card counts as one card, `page`.
 */
export function markTerms(root, page = root) {
  const { byForm, pattern } = getMatcher();
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (text) => (text.parentElement && !text.parentElement.closest(SKIP) && text.data.trim().length > 1
      ? NodeFilter.FILTER_ACCEPT : NodeFilter.FILTER_REJECT),
  });
  const texts = [];
  while (walker.nextNode()) texts.push(walker.currentNode);
  for (const text of texts) {
    const scope = text.parentElement.closest(SCOPE) || page;
    pattern.lastIndex = 0;
    if (!pattern.test(text.data)) continue;
    const parts = [];
    let last = 0;
    // Worked out before the search: it uses the same pattern, which keeps its position.
    const language = languageOf(text.data);
    pattern.lastIndex = 0;
    for (let match = pattern.exec(text.data); match; match = pattern.exec(text.data)) {
      const { term } = byForm.get(match[0]);
      if (scope.querySelector(`.term[data-term="${term.id}"]`) || parts.some((part) => part.dataset?.term === term.id)) continue;
      const node = document.createElement('span');
      node.className = 'term';
      node.tabIndex = 0;
      node.dataset.term = term.id;
      node.dataset.lang = language;
      node.setAttribute('aria-describedby', TIP_ID);
      node.textContent = match[0];
      parts.push(text.data.slice(last, match.index), node);
      last = match.index + match[0].length;
    }
    if (!parts.length) continue;
    parts.push(text.data.slice(last));
    const pieces = parts.filter((part) => part !== '');
    // In a flex or grid container every piece would become its own item on its own line.
    if (/flex|grid/.test(getComputedStyle(text.parentElement).display)) {
      const line = document.createElement('span');
      line.append(...pieces);
      text.replaceWith(line);
    } else {
      text.replaceWith(...pieces);
    }
  }
}

let tip = null;
let current = null;
let pinned = false;

function tipNode() {
  if (!tip) {
    tip = document.createElement('div');
    tip.id = TIP_ID;
    tip.className = 'term-tip';
    tip.setAttribute('role', 'tooltip');
    tip.hidden = true;
    document.body.append(tip);
  }
  return tip;
}

/** Shows the explanation of a marked word. */
function show(node, pin = false) {
  const box = tipNode();
  box.textContent = explanation(node.dataset.term, node.dataset.lang);
  box.lang = node.dataset.lang;
  box.hidden = false;
  current = node;
  pinned = pin;
  place();
}

/** Puts the explanation under the word, or above it when there is no room below. */
function place() {
  const box = tipNode();
  const word = current.getBoundingClientRect();
  if (word.bottom < 0 || word.top > window.innerHeight) { hide(); return; }
  // Measured at the left edge, where the box has its full width.
  box.style.left = '0px';
  box.style.top = '0px';
  const left = Math.max(EDGE, Math.min(word.left, window.innerWidth - box.offsetWidth - EDGE));
  const below = word.bottom + GAP;
  const above = word.top - box.offsetHeight - GAP;
  const top = below + box.offsetHeight > window.innerHeight - EDGE && above >= EDGE ? above : below;
  box.style.left = `${Math.round(left)}px`;
  box.style.top = `${Math.round(top)}px`;
}

function hide() {
  if (tip) tip.hidden = true;
  current = null;
  pinned = false;
}

let listening = false;
/** One set of listeners for the whole page: hover, keyboard focus and taps. */
function listen() {
  if (listening) return;
  listening = true;
  const termOf = (event) => (event.target instanceof Element ? event.target.closest('.term') : null);
  document.addEventListener('pointerover', (event) => {
    const node = termOf(event);
    if (node && event.pointerType === 'mouse' && !pinned) show(node);
  });
  document.addEventListener('pointerout', (event) => {
    const node = termOf(event);
    if (node && node === current && event.pointerType === 'mouse' && !pinned && !node.contains(event.relatedTarget)) hide();
  });
  document.addEventListener('focusin', (event) => { const node = termOf(event); if (node) show(node); });
  document.addEventListener('focusout', (event) => { if (termOf(event) === current) hide(); });
  document.addEventListener('click', (event) => {
    const node = termOf(event);
    if (!node) { if (current) hide(); return; }
    // A word inside a field's label must not switch the field.
    event.preventDefault();
    if (node === current && pinned) hide(); else show(node, true);
  });
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && current) hide();
    const node = termOf(event);
    if (node && (event.key === 'Enter' || event.key === ' ')) {
      event.preventDefault();
      if (node === current && pinned) hide(); else show(node, true);
    }
  });
  // The explanation follows its word; scrolling after a keyboard focus must not close it.
  let moving = false;
  const follow = () => {
    if (!current || moving) return;
    moving = true;
    requestAnimationFrame(() => { moving = false; if (current) place(); });
  };
  window.addEventListener('scroll', follow, { capture: true, passive: true });
  window.addEventListener('resize', follow);
}

/**
 * Marks known words under `root` now and in everything added later (panels drawn after a
 * request, re-rendered cards).
 */
export function watchTerms(root = document.body) {
  listen();
  markTerms(root);
  const pending = new Set();
  let scheduled = false;
  new MutationObserver((records) => {
    for (const record of records) {
      for (const node of record.addedNodes) {
        const element = node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement;
        if (element && !element.closest('.term, .term-tip')) pending.add(element);
      }
    }
    if (scheduled || !pending.size) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      for (const element of pending) if (element.isConnected) markTerms(element, root);
      pending.clear();
    });
  }).observe(root, { childList: true, subtree: true });
}
