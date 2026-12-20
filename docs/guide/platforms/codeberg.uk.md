# Codeberg

[English](codeberg.md)

## Швидкий спосіб

1. Відкрийте <https://codeberg.org/user/settings/applications>.
2. У розділі **Access tokens** натисніть **Generate new token**.
3. Вкажіть будь-яку назву. У **Select permissions** для **user** виберіть **Read and write**, натисніть **Generate token**.
4. Вставте токен у картку Codeberg і натисніть **«Створити застосунок»**.
5. Токен більше не потрібен, його можна видалити на тій самій сторінці.

## Або покроково на сервісі

1. На тій самій сторінці знайдіть **Manage OAuth2 applications**.
2. У блоці **Create a new OAuth2 application** заповніть **Application name** і **Redirect URIs**.
3. Залиште **Confidential client** і натисніть **Create application**.
4. Скопіюйте **Client ID** і **Client secret**.

Кнопка **«Зберегти й перевірити»** одразу спитає сервіс, чи підходять ключі. Значення для копіювання є в картці сервісу на вкладці **«Вхід»**.

Те саме можна зробити скриптом, який збереже ключі сам: `scripts/login/codeberg.sh` ([скрипти входу](../login-scripts.uk.md)).

Якщо щось не вийшло: [часті проблеми](../troubleshooting.uk.md#сервіс-не-приймає-ключі).
