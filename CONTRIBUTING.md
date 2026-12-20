# Contributing

**English** · [Українська](#як-долучитися)

SyrnykCast is an experimental alpha project. All its code was written by Claude at the owner's request, so every
change goes through automated checks, not only reading.

- **Bugs and ideas** go to Issues: what you did, what you expected and what happened. The text from «Copy a
  description for AI» or `syrnykcast ai-report` already strips addresses, keys and e-mail.
- **Changes** go as a pull request to `main`. Run `scripts/check.sh` first (with `--browser` if you changed pages)
  and update the documentation the change touches.
- **Project rules** are in [AGENTS.md](AGENTS.md), the same for people and for AI.
- **Requirements and plan**: [docs/REQUIREMENTS.md](docs/REQUIREMENTS.md),
  [docs/ROADMAP.md](docs/ROADMAP.md) (in Ukrainian). Refer to the requirement number (В-…) in the description of a change.
- **Vulnerabilities**: not in Issues, privately, see [SECURITY.md](SECURITY.md).

By sending a change you agree that it is distributed under the Apache-2.0 licence, like the rest of the code.

## Як долучитися

SyrnykCast — експериментальний проєкт на стадії alpha. Увесь код написав Claude на прохання власника, тож кожна
зміна проходить автоматичні перевірки, а не лише читання очима.

- **Помилки й пропозиції** — в Issues. Напишіть, що ви робили, чого чекали й що сталося. Опис для ШІ з кнопки
  «Скопіювати опис для ШІ» або з `syrnykcast ai-report` уже прибирає адреси, ключі й пошту.
- **Зміни** — через pull request у гілку `main`. Перед ним запустіть `scripts/check.sh` (з `--browser`, якщо
  змінювали сторінки) і оновіть документацію, яку зачіпає зміна.
- **Правила проєкту** — у [AGENTS.md](AGENTS.md), вони однакові для людей і для ШІ. Зокрема: захист від московії не
  прибирається й не послаблюється, російської локалізації немає, назви продукту не зашиваються в тексти інтерфейсу,
  токени й ключі ніколи не потрапляють у журнали.
- **Вимоги й план** — у [docs/REQUIREMENTS.md](docs/REQUIREMENTS.uk.md) і [docs/ROADMAP.md](docs/ROADMAP.md). У описі
  зміни посилайтеся на номер вимоги (В-…).
- **Переклад** — [docs/TRANSLATING.md](docs/TRANSLATING.uk.md).
- **Вразливості** — не в Issues, а приватно: [SECURITY.md](SECURITY.md).

Надсилаючи зміну, ви погоджуєтеся, що вона поширюється за ліцензією Apache-2.0, як і решта коду.
