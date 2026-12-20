# GitHub

[English](github.md)

## Створення застосунку

1. Відкрийте <https://github.com/settings/applications/new>. Це той самий шлях, що й **Settings → Developer settings → OAuth Apps → New OAuth App**.
2. Заповніть **Application name**, **Homepage URL** і **Authorization callback URL** значеннями з картки.
3. **Enable Device Flow** не вмикайте й натисніть **Register application**.
4. Скопіюйте **Client ID**, натисніть **Generate a new client secret** і скопіюйте секрет. GitHub покаже його лише один раз.
5. Вставте значення в картку GitHub на вкладці «Вхід».

Кнопка **«Зберегти й перевірити»** одразу спитає сервіс, чи підходять ключі. Значення для копіювання є в картці сервісу на вкладці **«Вхід»**.

Те саме можна зробити скриптом, який збереже ключі сам: `scripts/login/github.sh` ([скрипти входу](../login-scripts.uk.md)).

Якщо щось не вийшло: [часті проблеми](../troubleshooting.uk.md#сервіс-не-приймає-ключі).
