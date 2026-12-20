# Watch streaks

[Українською](streaks.uk.md)

A viewer who watches streams one after another builds a **watch streak** and gets channel points for each next stream
in a row. Every few streams in a row there is a **milestone** with a bigger reward. A missed stream resets the streak.
This is how Twitch does it (Watch Streaks); the numbers below are taken from its help ([docs/RESEARCH.md](../RESEARCH.md)).

The streak counts only on the site, for those who signed in: the viewer is recognised by the sign-in service's permanent
id, not by the name in the chat, so renaming does not break the streak and nobody can take someone else's.

## Turning it on and setting it up

1. Creator's panel → **Спільнота → Нагороди** (Community → Rewards), the **«Серія переглядів»** (Watch streak) card. On a
   new site streaks are already on, with numbers as on Twitch.
2. The **«Нараховувати бали за серію переглядів»** (Give points for watch streaks) tick turns streaks on and off.
3. The **«Нагороди»** (Rewards) block:

   | Field | Default | What it means |
   |---|---|---|
   | For the 2nd stream in a row | 300 | The first stream of a streak gives no points, as on Twitch. |
   | Added for each next one | 50 | The 3rd stream gives 350, the 4th 400. |
   | The largest reward for a stream | 450 | After that, each stream in a row gives this much. |
   | Milestone: every Nth stream in a row | 5 | The 5th, 10th, 15th… 0 turns milestones off. |
   | Milestone bonus | 500 | Added to the reward for the stream: the 5th stream gives 450 + 500. |

   Under the fields, a line shows the rewards for the 2nd to 6th streams with your numbers.
4. The **«Умови»** (Conditions) block:

   | Field | Default | What it means |
   |---|---|---|
   | Minutes to watch for a stream to count | 5 | Minutes count while the site's stream page is open. |
   | The shortest stream that counts | 10 min | A shorter stream neither extends nor breaks streaks. |
   | Break between streams | 30 min | A stream that starts before the break after the previous one has passed counts as the same stream. |

5. Press **«Зберегти»** (Save).

Streaks work only when points themselves are on (the **«Бали»** (Points) card in the same section). If points are off,
the streak card shows a red warning, and viewers do not see streaks.

## What the viewer sees

- **The points menu** (the button with points under the chat) shows a **watch streak** block at the top: how many
  streams in a row are collected, the longest streak, how many minutes of this stream are already watched, what the
  next stream in a row will give and how many streams until a milestone. The circles under the title are the streams
  up to the nearest milestone.
- When a stream counts and the streak grows, a notice appears in the corner of the chat: «Second stream in a row»,
  «Third stream in a row»… and how many points were given. At milestones — «Milestone! +… in all».
- Only the viewer sees the notice. The site does not tell other viewers about someone's streak.

## How it is counted

- Every minute during a stream, everyone who is signed in and keeps the stream page open gets a minute of watching.
- A stream counts for a viewer when they watched the required minutes and the stream itself lasts at least the
  shortest length.
- The streak grows if the viewer's previous counted stream is the last stream that counts before the current one.
  Otherwise the streak starts again from one stream.
- Points are given at once, together with the streak growing. The subscriber multiplier does not apply to streaks: on
  Twitch it concerns only points for watching.

## Safeguards

- **The site works only during streams.** Streaks, minutes of the current stream and points are kept in the database.
  After the start the site carries on from the same place; between streams the site may be off.
- **Restarting OBS or the server in the middle of a stream** does not break streaks: if the stream starts again before
  the break has passed, it is the same stream, and the minutes already watched are kept.
- **A short test stream** (shorter than the shortest length) breaks nobody's streak.
- **Impossible numbers** are not saved, and the panel explains what is wrong: the largest reward below the first one, a
  milestone every 1st stream, rewards above 100,000, watching above 4 hours.

## Differences from Twitch

- Twitch has no separate milestones «every 5 streams»: after the 5th stream each next one gives the same 450. The
  milestone is a SyrnykCast addition; to have it exactly as on Twitch, set **«Віха: кожен N-й етер поспіль»**
  (Milestone: every Nth stream in a row) to 0.
- Twitch lets you restore a streak within 24 hours by watching the recording of the missed stream. SyrnykCast does not
  keep stream recordings for this, so there is no restoring.
- On Twitch the streamer cannot change the numbers, only turn streaks off. Here you set the numbers and conditions.
