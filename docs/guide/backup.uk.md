# Резервні копії

[English](backup.md)

> Найпростіша копія — архів перенесення: Панель автора → «Перенесення сайту» → «Завантажити архів» або команда
> `syrnykcast export`. Його можна зробити, не зупиняючи сайт, і він перевіряється байт у байт. Записи етерів беруться,
> якщо позначити їх у панелі або додати до команди `--recordings`. Див. [moving.md](moving.uk.md).

Усе важливе лежить в одній теці даних:

| Файл | Що в ньому |
|---|---|
| `syrnykcast.db` | люди, чат, налаштування, емоджі, нагороди, зашифровані ключі |
| `secret.key` | ключ, яким зашифровано секрети в базі |
| `clips/kept` | кліпи, показані на сайті (якщо ви не вибрали для них інший диск) |
| `recordings` | записи етерів |
| `rtmps`, `piper` | сертифікат RTMPS і голоси Piper |
| `syrnykcast.db-wal`, `syrnykcast.db-shm` | службові файли бази, можуть з'являтися під час роботи |

**Зберігайте `syrnykcast.db` і `secret.key` разом.** Без `secret.key` програма не прочитає збережені токени й ключі сервісів. Копія дає повний доступ до сайту, тому тримайте її там, куди не мають доступу інші.

Роблячи копію, зупиняйте сервер: так база не зміниться посеред копіювання. Це займає кілька секунд.

## Docker

Виконуйте команди в теці з вашим compose-файлом. Запам'ятайте контейнер:

```bash
id=$(docker compose ps -aq syrnykcast)
```

Зупиніть сервер:

```bash
docker compose stop syrnykcast
```

Збережіть теку даних в один файл:

```bash
docker cp "$id:/data" - > "syrnykcast-$(date +%F).tar"
```

Запустіть сервер знову:

```bash
docker compose start syrnykcast
```

### Відновлення в Docker

Спершу зробіть свіжу копію поточного стану, як описано вище. Наступні кроки **видаляють поточні дані** сервера.

Дізнайтеся назву тому:

```bash
volume=$(docker inspect "$id" --format '{{range .Mounts}}{{if eq .Destination "/data"}}{{.Name}}{{end}}{{end}}')
```

Приберіть контейнер і том:

```bash
docker compose rm -sf syrnykcast
```

```bash
docker volume rm "$volume"
```

Створіть порожній контейнер, не запускаючи його:

```bash
docker compose up --no-start syrnykcast
```

Перепишіть змінну на новий контейнер:

```bash
id=$(docker compose ps -aq syrnykcast)
```

Покладіть дані назад, вказавши свій файл копії:

```bash
docker cp - "$id:/" < syrnykcast-2026-11-19.tar
```

Запустіть сервер:

```bash
docker compose start syrnykcast
```

## Звичайна програма зі службою dinit

Дані лежать у `/var/lib/syrnykcast`.

```bash
sudo dinitctl stop syrnykcast
```

```bash
sudo tar -C /var/lib -czpf "$HOME/syrnykcast-$(date +%F).tar.gz" syrnykcast
```

```bash
sudo dinitctl start syrnykcast
```

### Відновлення

Зупиніть службу:

```bash
sudo dinitctl stop syrnykcast
```

Відкладіть поточні дані, не видаляючи їх:

```bash
sudo mv /var/lib/syrnykcast "/var/lib/syrnykcast.old-$(date +%s)"
```

Розпакуйте копію, вказавши свій файл:

```bash
sudo tar -C /var/lib -xzpf "$HOME/syrnykcast-2026-11-19.tar.gz"
```

```bash
sudo dinitctl start syrnykcast
```

## Як часто

Робіть копію перед кожним оновленням і час від часу після змін налаштувань. Тримайте хоча б одну копію поза цим комп'ютером. Періодично пробуйте відновлення: копія, яку ні разу не відновлювали, ще нічого не гарантує.
