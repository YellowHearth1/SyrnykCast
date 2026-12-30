# Встановлення через Docker або Podman

[English](CONTAINERS.md)

SyrnykCast не потребує відеокарти: відео кодує OBS на вашому комп'ютері. Тому контейнер типово працює без драйверів NVIDIA й не залежить від їхніх оновлень.

## Новий сервер

Найпростіше однією командою з теки репозиторію: скрипт перевіряє Docker, порти й домен, запускає все й
відкриває сторінку першого налаштування вже з кодом (докладно в [посібнику](guide/install.uk.md#спосіб-1-docker)).

```bash
deploy/container/start.sh
```

Вручну:

```bash
cd deploy/container
```

```bash
cp .env.example .env
```

Впишіть домен у `.env`, потім:

```bash
docker compose up -d --build
```

Для Podman:

```bash
podman build -f deploy/container/Containerfile -t syrnykcast:local .
```

```bash
podman compose -f deploy/container/compose.yaml up -d
```

На роутері перенаправте TCP 80, TCP 443, UDP 8189 і TCP 8189 на цей комп'ютер.

## Наявний стек із Caddy

1. Зберіть образ `syrnykcast:local`.
2. Додайте службу з `deploy/container/existing-stack.compose.yaml` у свій compose-файл.
3. У Caddyfile додайте сайт:

```caddyfile
stream.example.ua {
	reverse_proxy syrnykcast:8080 {
		flush_interval -1
	}
	handle_errors {
		respond "Сервер тимчасово недоступний" {err.status_code}
	}
}
```

Блок `handle_errors` обов'язковий: без нього Caddy записує невдалі запити разом з IP-адресами глядачів у свій журнал. Директиву `log` у блок сайту не додавайте.

Рядок `runtime: runc` важливий, якщо у Docker типовим є `nvidia`: тоді оновлення драйвера не зупинить SyrnykCast.

## Відеокарта в контейнері

Файл `gpu.compose.yaml` дає контейнеру доступ до NVIDIA для перевірки кодувальників. Потрібен `nvidia-container-toolkit`.
Сам сервер відеокарту не відкриває: нею користується лише ізольований помічник.

На драйвері NVIDIA 580 перевірено: контейнер бачить відеокарту, а `h264_nvenc` і `hevc_nvenc` кодують успішно. FFmpeg в образі створено під старіший NVENC API, тому застарілі драйвери йому не заважають.

## Двофакторний вхід

На сайті з HTTPS адмінка відкриється лише після налаштування кодів у розділі «Безпека». Якщо втрачено телефон і коди відновлення:

```bash
docker exec syrnykcast syrnykcast reset-2fa --env
```

## Перше налаштування лише на цьому комп'ютері

Через інтернет створити власника неможливо. Служба відкриває окремий локальний порт 8081, а Compose публікує його лише на `127.0.0.1`. Caddy на цей порт не веде.

Скрипт `start.sh` відкриває сторінку першого налаштування сам. Інакше посилання, у якому код уже є, покаже
команда (для Podman — `podman exec`):

```bash
docker exec syrnykcast syrnykcast setup-link
```

Відкрийте його на комп'ютері сервера. Коли власника вже створено, команда показує адресу адмінки. Сам код лежить у
файлі `/data/setup-code` і має 32 літери й цифри. Знак `%` після нього, який показує zsh, до коду не належить, але
сайт однаково його відкине. Адмінка працює там само: <http://localhost:8081/admin>. Якщо порт 8081 був зайнятий,
скрипт вибрав інший і записав його в `SYRNYKCAST_LOCAL_PORT` у файлі `.env`. Вхід власника через публічну адресу закрито, поки ви не дозволите його в розділі «Безпека», а для цього потрібен двофакторний вхід.

## Емоджі з теки

Команда бере всі PNG, GIF, WebP і JPEG з теки, стискає їх так само, як адмінка, і додає в чат. Назви беруться з імен файлів:
`BONKTHESTREAMER-4x.gif` стає `:BONKTHESTREAMER_4x:`. Наявні емоджі не замінюються, тож команду можна повторювати.

Без контейнера:

```bash
syrnykcast import-emoji --config /etc/syrnykcast/syrnykcast.toml ~/emoji
```

У Docker теку треба показати контейнеру. Найпростіше одноразовим контейнером із тим самим томом даних:

```bash
docker run --rm -e SYRNYKCAST_BASE_URL=https://stream.example.ua -v ПАПКА_syrnykcast_data:/data -v ~/emoji:/import:ro syrnykcast:local import-emoji --env /import
```

Перевірено 18 листопада 2026 на копії: 498 файлів (72 МБ) стали 498 емоджі на 9,5 МБ за 45 секунд, повторний запуск нічого не додає.
