# Google

[English](google.md)

Цей вхід для глядачів, які приходять з YouTube. Сайт просить лише ім'я, аватарку й постійний номер акаунта. Пошта й доступ до YouTube йому не потрібні.

Створіть для входу **окремий проєкт**, не той, що для бота YouTube. Тоді вхід глядачів не залежатиме від обмежень бота.

1. У [Google Cloud](https://console.cloud.google.com/) створіть проєкт: список проєктів угорі, **New project**.
2. Відкрийте [Google Auth Platform → Branding](https://console.cloud.google.com/auth/branding) і натисніть **Get Started**. Укажіть назву й пошту, в **Audience** виберіть **External**, додайте контактну пошту, погодьтеся з правилами й натисніть **Create**.
3. В [Audience](https://console.cloud.google.com/auth/audience) натисніть **Publish app**. Без цього ввійти зможуть лише додані вручну тестові акаунти.
4. На сторінці [Clients](https://console.cloud.google.com/auth/clients) натисніть **Create Client**, виберіть **Web application**.
5. В **Authorized redirect URIs** додайте адресу з картки Google.
6. Натисніть **Create** і скопіюйте **Client ID** та **Client secret**. Секрет показується лише один раз.

Кнопка **«Зберегти й перевірити»** одразу спитає сервіс, чи підходять ключі. Значення для копіювання є в картці сервісу на вкладці **«Вхід»**.

Те саме можна зробити скриптом, який збереже ключі сам: `scripts/login/google.sh` ([скрипти входу](../login-scripts.uk.md)).

Якщо щось не вийшло: [часті проблеми](../troubleshooting.uk.md#сервіс-не-приймає-ключі).
