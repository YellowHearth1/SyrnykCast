# Polls and bets with points

[Українською](votes.uk.md)

You ask a question, and viewers press an option right above the site's chat. With bets, viewers stake the channel's
points on how something on stream ends, for example «Will I finish the game this stream?».

Viewers vote and bet only on the site, because there the viewer is surely recognised. The bot announces the start and
the result in the chat, so viewers on Twitch and YouTube learn about the poll too.

## Polls

1. Creator's panel → **Етер → Голосування й ставки** (Stream → Polls and bets), card **«Нове голосування»** (New poll).
2. Write the **question** and 2 to 5 **options** (the «Додати варіант» (Add an option) button).
3. Choose **how long it lasts**: from 30 seconds to 30 minutes.
4. **The price of an extra vote in points**: 0 means everyone has just one free vote. If you set, for example, 10, after
   the free vote a viewer can buy more votes at 10 points each (1, 5 or 10 at a time).
5. **«Почати голосування»** (Start the poll). The card appears above the chat for every viewer, with a timer.

When the time runs out, the poll ends by itself, and the bot writes in the chat which option won and how much it got.
To end earlier, press **«Завершити зараз»** (End now). The results stay above the chat for two more minutes.

People can also vote with a top-up of the monobank jar if you turned that on
([a viewer's choice in the jar's comment](jar-choice.md)). One donation is one vote whatever its sum. Such votes are part
of the total, and the card shows how many there are: "3 votes · 1 by donations".

## Bets

1. Card **«Нові ставки»** (New bets): write what the bet is about and 2 to 5 options (for example «Yes» and «No»).
2. Choose **how long bets are taken**: from 30 seconds to 30 minutes. **«Відкрити ставки»** (Open bets).
3. A viewer enters an amount and presses an option. You can bet on only one option, and add to your bet as many times as
   you like.
4. When the time runs out, bets stop by themselves. To stop earlier, press **«Зупинити ставки»** (Stop bets).
5. When it is clear how everything ended, press **«Переміг „…“»** (… won) next to the right option.

**How the winnings are split.** Everyone who guessed right gets their bet back and an **equal share** of all the points
of those who lost, regardless of how much they bet themselves. The share is rounded **up** to a whole point: if 1 point
was lost and there are five winners, each gets 1 point on top. If nobody guessed right, or you pressed **«Скасувати й
повернути бали»** (Cancel and return the points), everyone gets their points back.

## Where they show on the site

Polls and bets stand above the chat. A viewer can fold them with «Later» into one line with the time left. When the
chat is hidden or the video is on the whole screen, the same cards show over the video. In the «Де видно на сайті»
(Where they show on the site) card you can keep only one of the two places.

## On the stream screen

To let viewers on Twitch and YouTube see the poll and the bets, add `/votes-overlay` to OBS as a browser source (the
address is in the «На екрані етеру» (On the stream screen) card). Each option gets its bar and share, with the time left
and the site to vote on underneath. While nothing is running the page is empty and transparent; the results stay as long
as the site shows them.

## Who can manage them

The channel owner and everyone given the **«Керувати нагородами»** (Manage rewards) right in «Люди й ролі» (People and
roles).

## If the site was switched off

The deadlines are kept on the server. If the computer was switched off in the middle of a poll or bets, after the start
the site ends whatever has run out of time and announces the result. Points staked on bets do not disappear: they wait
until you pick the winner or cancel the bets.

## What can go wrong

- *«Попереднє ще триває»* (The previous one is still running) — there can be one poll and one set of bets at a time. End
  the previous one.
- *«Не вистачає балів»* (Not enough points) — the viewer has too few points for extra votes or a bet.
- *«Ви вже поставили на інший варіант»* (You already bet on another option) — the option cannot be changed after a bet,
  you can only add to your own.
- *«Час вийшов»* (Time is up) — bets have already stopped or the poll has ended.
