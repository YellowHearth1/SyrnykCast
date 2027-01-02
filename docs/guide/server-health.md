# The state of the server

[Українською](server-health.uk.md)

The owner panel → «Сайт і безпека» (Site and security) → **«Стан сервера»** (The state of the server) shows whether the
computer SyrnykCast runs on copes. You need no terminal to see it.

## What is there

- **«Процесор»** (Processor): how much of all its cores together is busy.
- **«Пам'ять»** (Memory): how much of the computer's memory is taken, and how much of it the server itself takes.
- **«Віддає в мережу»** (Sends to the network): everything the computer sends. During a stream it is above all the video for
  viewers: compare it with the upload speed your provider promises.
- **«Остання година»** (The last hour): three charts. Point at a chart to see the number at that minute. A gap in the line
  means the server was not running then.
- **«Останні збої»** (The latest troubles): warnings and errors from the server's log since it started, the newest on top.
  The same ones are gathered into one line.

These are the numbers of the whole computer, other programs included. The server looks at them every ten seconds, keeps an
hour in its own memory only and sends them nowhere. Only the owner sees them.

## When the panel warns you

The warning appears here and on the panel's home page:

- **The processor has been fully busy for two minutes.** Make fewer qualities or a smaller picture, or close other programs.
  There is more advice in the [guide for a weak computer](weak-computer.md).
- **Almost all memory is taken.** When it runs out, the system may close the server in the middle of a stream.
- **The server does not keep up.** Most often a busy processor or a very slow disk is to blame.
- **The clock shows the wrong time.** Then even right codes of the two-factor sign-in do not fit, and the schedule and
  timeouts go wrong. Turn on time from the internet: `sudo timedatectl set-ntp true`; on a system without systemd install
  `chrony`. If Windows is on the same computer and the time is off by a few hours, run
  `sudo timedatectl set-local-rtc 1` as well. A flat battery on the motherboard also loses the time when the computer has
  been off for long.

The server takes the right time from GitHub's answer when it asks about a new version once a day; there is no separate
request for it. Until the first answer the panel compares the server's clock with your browser's. While the time is wrong
the server checks it every ten minutes, so the warning goes away by itself.

## If somebody helps you with the server

The **«Скопіювати все»** (Copy all) button under the troubles takes them with their time and text. Read the text before you
send it: there are no viewers' addresses in it, but there may be names of your files and services.
