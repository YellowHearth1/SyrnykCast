# How to compare the delay with Twitch

[Українською](LATENCY.uk.md)

You need a short stream on Twitch, so the channel is live during the check.

1. Start SyrnykCast and open `/admin` in the browser, section «Трансляція» (Stream).
2. In OBS create a separate scene. Add a **Browser Source** with the address `https://your-site/latency/source`, size 1920×1080. The source must fill the whole frame.
3. Set OBS's main output to the **WHIP** service with the server and key from the admin panel.
4. In `obs-multi-rtmp` add an output to Twitch.
5. Start both outputs.
6. In Chromium open `https://your-site/latency`, enter the Twitch channel name and press «Відкрити плеєри» (Open the players; the page is in Ukrainian for now).
7. When both players show the black-and-white stripe, press «Почати вимірювання» (Start measuring) and choose this tab.
8. Wait two minutes. Press «Скопіювати результат» (Copy the result) and save the text.

## What the numbers mean

- **SyrnykCast, directly**: the time from a frame in OBS to its display in your browser.
- **On screen**: the same time, read from the captured tab. This way both players are measured alike.
- **The difference on screen** answers which one is ahead.

To check over the internet, open `/latency` on another computer or on a phone over the mobile network. Tab capture is not available on a phone, but the direct SyrnykCast figure works.

To check the tool without Twitch, the page `/latency?second=self&delay=1500` adds a second player with an artificial delay.
