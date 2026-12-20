# Twitch and YouTube chat rules and how SyrnykCast follows them

[Українською](PLATFORM_RULES.uk.md)

Checked on 19 November 2026 against the platforms' own pages. Rules change, so every few months it is worth looking
through the links below and updating this file.

## Sources

| Platform | Page | What it says about chat |
| --- | --- | --- |
| Twitch | [Community Guidelines](https://safety.twitch.tv/s/article/Community-Guidelines) | The rules apply to video, chat, private messages and the accounts themselves. |
| YouTube | [Hate speech policy](https://support.google.com/youtube/answer/2801939) | Applies to comments and live streams, so to the chat too. |
| YouTube | [Harassment & cyberbullying policy](https://support.google.com/youtube/answer/2802268) | Mentions harassment through live chat separately. |
| YouTube | [Suicide, self-harm, and eating disorders policy](https://support.google.com/youtube/answer/2802245) | Encouraging self-harm in comments and chat is forbidden. |
| YouTube | [Spam, deceptive practices, & scams](https://support.google.com/youtube/answer/2801973) | Spam, scam links, evading filters with altered spelling. |
| YouTube | [Moderate live chat](https://support.google.com/youtube/answer/9826490) | The creator's tools: blocked words, holding questionable messages, moderators. |

## The main point for the streamer

Twitch says plainly in its harassment section that streamers are expected to remove slurs from their stream and chat. A
channel is not blocked if its creator uses the tools in good faith: AutoMod, timeouts, bans. That is why SyrnykCast does
not mask the worst with asterisks, but deletes the message at once and lets the streamer decide what to do with the
author.

On YouTube a chat violation punishes the message's author, but repeated violations on a channel may affect the channel
too. The creator's tools on YouTube are blocked words, holding questionable messages and moderators. SyrnykCast works
alongside them, not instead of them.

## What both platforms forbid

- **Slurs based on group identity.** Race, ethnicity, national origin, religion, sex, gender, orientation, disability and
  other protected characteristics. This includes derogatory names for people by these characteristics and comparing
  people to animals or disease.
- **Harassment.** Personal attacks, threats, calls to attack a person, organised raids.
- **Calls to self-harm.** For example «kys» or «вбийся», even «as a joke».
- **Threats and violence.** On Twitch this is zero tolerance; the account is blocked permanently.
- **Sexual harassment.** Unwanted comments about the body and appearance, emoji included.
- **Other people's personal data.** A person's address, phone or email without their consent.
- **Spam and scams.** Repeated messages, links to harmful sites, evading the filter with altered spelling. Twitch
  separately forbids links to sites with slots, roulette and dice.
- **Names.** Twitch has stricter requirements for names than for messages, because a name is visible everywhere.

## How it works in SyrnykCast

| What | Twitch | YouTube | This site |
| --- | --- | --- | --- |
| Slurs against Ukrainians (`anti-ukrainian`) | delete | delete | delete |
| Racist slurs (`racial`) | delete | delete | delete |
| Homophobic and transphobic slurs (`homophobic`) | delete | delete | delete |
| Disability slurs (`ableist`) | delete | delete | delete |
| Calls to self-harm (`self-harm`) | delete | delete | delete |
| «москаль», «кацап» (`national-mild`) | asterisks: `к***п` | allowed | allowed |
| Messages in muscovite | by setting | by setting | by setting |
| Links in messages the bot forwards to a platform | `[посилання]` | `[посилання]` | — |

- The filter sees words disguised with look-alike letters, dots and spaces (`х0х0л`, `к.а.ц.а.п`).
- Offensive words merged with others in a name (`strimerpidaras`) do not get into the bot's messages: instead of the name
  the bot writes «глядач» (viewer).
- Everything deleted goes into the **«Removed by the filter»** queue. It is visible in the studio (the «Видалено
  фільтром» tab) and to moderators next to the message field: a red button with a shield and a number. Each entry has
  four decisions:
  - **Ban** where the message was written and on this site. The button asks to be pressed once more.
  - **Timeout** for 1 minute, 10 minutes, an hour or a day.
  - **Immunity**: this filter no longer touches the author. Only someone who manages the bot gives immunity from banned
    words. Text from such a person going to other platforms still passes that platform's filter. Immunity can be taken
    away in the same studio tab.
  - **Skip**: close the entry and do nothing more.
- Entries disappear by themselves after 30 days, so that other people's messages are not kept longer than needed.

## The muscovite language filter

New installations delete messages in muscovite on all platforms; this can be changed in the studio, in «Заборонені
слова» → «Мова повідомлень» (Banned words → Message language). Each deleted message goes into the same «Removed by the
filter» queue, where the author can be given immunity from the language rule.

How the language is recognised:

1. By letters. Muscovite has no `і ї є ґ ў`, Ukrainian has no `ы э ё ъ`, Belarusian has no `и щ ъ`.
2. By very common words that Ukrainian and Belarusian don't have in that spelling: «что», «это», «сейчас».
3. By three-letter combinations. The table was built from open [Tatoeba](https://tatoeba.org) sentences and
   [UniMorph](https://github.com/unimorph/bel) word forms; the sources and licences are in
   [THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md). The table works only together with the first two steps. If a
   message could be Ukrainian, much more evidence is needed.

Messages shorter than three words or twelve letters are not checked.

A check on 19 November 2026 on Tatoeba sentences the table was not built from:

| Sentences | How many checked | How many hidden |
| --- | --- | --- |
| Ukrainian | 94,388 | 1 (with the misspelling «терпыти», because of the letter «ы») |
| Belarusian | 7,287 | 1 (actually a muscovite sentence, mislabelled in Tatoeba) |
| muscovite | 154,682 | 126,794, that is 82 %; earlier the filter caught about 51 % |

To rebuild the table, download the same data and run the program; how exactly is written at the top of
`crates/syrnyk-core/examples/train_language.rs`. It prints the same numbers itself.

## What a word filter cannot do

Words don't carry intent. Harassment without swearing, sexual hints, someone else's address or phone number pass the
filter. That needs live moderators and the platforms' own tools:

- **Twitch:** turn on AutoMod in the channel's moderation settings (level 2 or higher) and «Blocked Terms» for what
  SyrnykCast does not have.
- **YouTube:** in YouTube Studio, in the community moderation settings, turn on holding potentially inappropriate
  messages at least at the Basic level (that is what YouTube's help calls it).

## What could be added next

- Finding phone numbers and addresses in messages, holding them until a moderator decides.
- A list of banned gambling domains, following Twitch's rules.
- Holding messages from new accounts for their first minutes, as a «newcomer mode».
