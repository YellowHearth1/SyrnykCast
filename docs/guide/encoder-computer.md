# A separate encoder computer

[Українською](encoder-computer.uk.md)

When the computer with OBS cannot keep up with encoding several qualities and streaming to several platforms, another
computer on your local network takes over this work — an **encoder** with a video card. It runs SyrnykCast:

- OBS sends it **one** stream;
- the encoder makes lighter qualities from it for the site's viewers ([who makes the qualities](obs.md));
- the encoder forwards the stream to Twitch and YouTube itself ([streaming to Twitch and YouTube through the
  server](restream.md)), so OBS needs no plugin, and «Stop Streaming» ends the stream everywhere.

## What you need

- An encoder computer with Linux and a video card (NVIDIA, AMD or Intel) or a strong processor. A laptop works too if it
  runs on mains power.
- A wired connection to the router if possible: Wi-Fi keeps an even video stream worse.
- An upload speed that is enough for the site's viewers and for each platform separately.

## Step 1. SyrnykCast on the encoder

1. Install SyrnykCast on the encoder following the [installation guide](install.md).
2. Keep the data folder on the encoder's **own** disk. The server does not start with the data folder on a network
   disk: the site's database can get damaged there
   ([data folder on a separate disk](install.md#the-data-folder-on-a-separate-disk)).
3. Fix the encoder's address in the router: in the router's DHCP settings find the encoder in the list of address
   leases and make the lease static.
4. Forward the site's ports on the router to this address, as in the [installation guide](install.md): TCP 80, TCP
   443 and the video port, UDP and TCP (8189 by default).

## Step 2. OBS on the gaming computer

Connect OBS to the site as usual ([connecting OBS](obs.md)): the WHIP service, the address and the key
from the creator's panel. On the «Stream» page in OBS choose **1 layer** (no simulcast) and an H.264 encoder with the
bitrate of the highest quality viewers will see.

## Step 3. Qualities and platforms

In the creator's panel (in Ukrainian for now), section **Етер → Трансляція** (Stream → Broadcast):

1. «Хто робить якості для глядачів» (Who makes qualities for viewers) → **Сервер SyrnykCast** (the SyrnykCast
   server), encoder «Самостійно (спершу відеокарта)» (automatically, video card first). The «Перевірити комп'ютер»
   (Check the computer) button shows which encoders work on the encoder computer and how fast.
2. «Етер на Twitch, YouTube й інші сервіси» (Streaming to Twitch and YouTube) → stream keys and ticks for the platforms you need
   ([step by step](restream.md)). For Twitch choose a server quality of 1080p or 720p if the original is
   above 6 Mbit/s.

## Files and backups

Emoji, stickers, settings and history live in the site's database on the encoder. A separate store for them on another
computer or in the cloud is not done yet (В-506). So that the data is not lost, make [backups](backup.md) (in
Ukrainian) to another computer or a network disk.
