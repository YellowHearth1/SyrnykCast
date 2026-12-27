# Room on the disk

[Українською](disk-space.uk.md)

A full disk stops the database, and with it the chat, sign-ins and donations. So the server watches the free space and
warns you before it runs out.

The owner panel → «Сайт і безпека» (Site and security) → **«Місце на диску»** (Room on the disk) shows how much is free and
what takes the rest: recordings, clips, the database, backups, voices. Under each there is a link to where you decide how
much it may take.

## What the server does by itself

- **Less than 10 GB free** (or less than a tenth of a small disk): a warning on the panel's home page and a message through
  [webhooks](admin.md) with the «Нагадування безпеки» (Security reminder) event, once a day while it lasts.
- **Less than 1.5 GB:** of the scheduled [backups](backup.md) on the same disk only the newest stays.
- **Less than 0.5 GB:** the site takes no new pictures and files, so that the chat and sign-ins go on.
- **Recordings and clips** have their own limits and stop earlier: see [recordings](recordings.md).
- **Pictures nothing shows** and previews of links nobody can see any more are removed without you.
- A file left by an interrupted download of the whole site is removed after a day.

## If there is little room

1. Look at the top line of the list: usually it is the recordings. Delete the ones you don't need or lower their limit.
2. Store the chat for fewer days: «Налаштування» (Settings) → «Скільки зберігати чат» (How long to keep the chat).
3. Put clips or backups on another disk: `clips_dir` and `backup_dir` in the server's settings file.
4. After deleting much from the database press **«Стиснути базу»** (Compact the database). The button shows when at least
   50 MB in the file are empty. The site stands still while it works, usually under a minute, so it waits until the stream
   is over.
