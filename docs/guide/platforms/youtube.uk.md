# YouTube

[English](youtube.md)

Ключі потрібні лише боту й спільному чату. Глядачі через Google на сайт не входять.

## Створення застосунку

1. У [Google Cloud](https://console.cloud.google.com/) створіть проєкт: список проєктів угорі, **New project**.
2. Увімкніть [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com) кнопкою **Enable**.
3. Відкрийте [Google Auth Platform → Branding](https://console.cloud.google.com/auth/branding) і натисніть **Get Started**. Укажіть назву й пошту, в **Audience** виберіть **External**, додайте контактну пошту, погодьтеся з правилами й натисніть **Create**.
4. В [Audience](https://console.cloud.google.com/auth/audience) у блоці **Test users** натисніть **Add users** і додайте Google-акаунт бота.
5. На сторінці [Clients](https://console.cloud.google.com/auth/clients) натисніть **Create Client**, виберіть **Web application**.
6. В **Authorized redirect URIs** додайте обидві адреси з картки: адресу сайту й `http://localhost:8081/auth/callback/youtube`.
7. Натисніть **Create** і скопіюйте **Client ID** та **Client secret**. Секрет показується лише один раз.

## Важливо про режим Testing

Поки застосунок у режимі **Testing**, Google скасовує доступ бота через 7 днів. Щоб цього уникнути, опублікуйте застосунок кнопкою **Publish app** в Audience. Google може попередити, що застосунок не перевірено: для власного акаунта бота це очікувано.

## Підключення бота

Докладно, з усіма можливостями: [боти Twitch і YouTube](../bots.uk.md).

На вкладці **«Бот і платформи»**, відкритій як `http://localhost:8081`, натисніть **Підключити** біля **YouTube: акаунт бота**. Дайте цьому акаунту права модератора у своєму чаті.

Кнопка **«Зберегти й перевірити»** одразу спитає сервіс, чи підходять ключі. Значення для копіювання є в картці сервісу на вкладці **«Вхід»**.

Те саме можна зробити скриптом, який збереже ключі сам: `scripts/login/youtube.sh` ([скрипти входу](../login-scripts.uk.md)).

Якщо щось не вийшло: [часті проблеми](../troubleshooting.uk.md#сервіс-не-приймає-ключі).
