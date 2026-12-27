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

Якщо стара версія не працює з оновленою базою, відновіть копію, зроблену перед оновленням.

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

## Після оновлення

Відкрийте сайт, налаштування й сторінку `/check` з телефона через мобільний інтернет. Браузер глядача сам підхопить нову версію сторінок.
