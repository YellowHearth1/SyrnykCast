# Оновлення й відкат

[English](update.md)

Перед оновленням, яке змінює базу, сервер сам робить [резервну копію](backup.uk.md); все ж майте й свою на іншому диску. Нова версія може додати таблиці в базу, а стара про них нічого не знатиме.

Коли виходить нова версія, про неї каже головна сторінка панелі. Що змінилося, написано в [CHANGELOG.uk.md](../../CHANGELOG.uk.md).

## Docker

Якщо сервер запущено скриптом `deploy/container/start.sh`, отримайте нову версію (наприклад, `git pull`) і
запустіть той самий скрипт у корені репозиторію:

```bash
deploy/container/start.sh
```

Перед збиранням скрипт сам позначає поточний образ як `syrnykcast:before-update`, тож відкат такий самий, як
нижче, у теці `deploy/container`. Домен і порти скрипт бере з `deploy/container/.env` і нічого не питає.

Без скрипту команди для збирання виконуйте в корені репозиторію. Позначте поточний образ, щоб було куди
повернутися:

```bash
docker tag syrnykcast:local syrnykcast:before-update
```

Зберіть новий образ:

```bash
docker build -f deploy/container/Containerfile -t syrnykcast:local .
```

У теці з compose-файлом перезапустіть лише цю службу:

```bash
docker compose up -d --no-deps syrnykcast
```

Перевірте стан. Через кілька секунд у рядку служби має бути `healthy`:

```bash
docker compose ps syrnykcast
```

### Відкат у Docker

Поверніть старий образ:

```bash
docker tag syrnykcast:before-update syrnykcast:local
```

```bash
docker compose up -d --no-deps syrnykcast
```

Якщо нова версія змінювала базу, стара не запуститься: вона не знає нових таблиць і писала б у них неправильно. Журнал
служби (`docker compose logs syrnykcast`) каже це й показує готову команду з копією, зробленою перед оновленням,
наприклад:

```bash
docker compose stop syrnykcast && docker compose run --rm syrnykcast import /data/backups/before-update-1767000000000.tar && docker compose up -d syrnykcast
```

Сайт повернеться до стану перед оновленням. База з усім, що сталося після нього (повідомлення, донати, покупки), перейде
в теку `before-import-…`; записи етерів і решта копій лишаться на місці. Щоб не втрачати цих подій, краще поставити
новішу версію знову.

## Звичайна програма

Зберіть нову версію в корені репозиторію:

```bash
cargo build --release -p syrnykcast
```

Збережіть стару програму:

```bash
sudo cp /usr/bin/syrnykcast /usr/bin/syrnykcast.old
```

Зупиніть службу, замініть файл і запустіть її:

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo install -m755 target/release/syrnykcast /usr/bin/syrnykcast
```

```bash
sudo dinitctl start syrnykcast
```

### Відкат

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo mv /usr/bin/syrnykcast.old /usr/bin/syrnykcast
```

```bash
sudo dinitctl start syrnykcast
```

Якщо нова версія змінювала базу, стара не запуститься й покаже в журналі команду, яка повертає копію, зроблену перед
оновленням. Виконайте її від користувача служби, поки сервер зупинено, наприклад:

```bash
sudo -u syrnykcast syrnykcast import --config /etc/syrnykcast/config.toml /var/lib/syrnykcast/backups/before-update-1767000000000.tar
```

Що при цьому повертається, а що лишається, написано вище, у відкаті для Docker.

### Стара версія на новішій базі

Коли відкат потрібен негайно, а втратити останні події не можна, стару версію можна запустити й на новішій базі: зі
змінною середовища `SYRNYKCAST_NEWER_DATABASE=1` (для systemd — рядок `Environment=SYRNYKCAST_NEWER_DATABASE=1` у службі,
у Docker — рядок `SYRNYKCAST_NEWER_DATABASE: "1"` у розділі `environment` файлу `compose.yaml`). Частина розділів може не
працювати. Приберіть змінну, щойно поставите новішу версію знову.

## Після оновлення

Відкрийте сайт, налаштування й сторінку `/check` з телефона через мобільний інтернет. Браузер глядача сам підхопить нову версію сторінок.
