# Installation in plain words

[Українською](INSTALL.uk.md)

A longer version that explains every step is the [owner's guide](guide/README.md) (in Ukrainian for now).

## 1. What you need

- A computer or VPS with Linux.
- OBS Studio 32.1 or newer. On NVIDIA 580xx drivers you need a build with NVENC 13.0, for example OBS-Legacy.
- A domain, if viewers will come from the internet.
- Caddy, FFmpeg.

On Arch or Artix:

```bash
sudo pacman -S --needed caddy ffmpeg rust cmake clang
```

## 2. Build the program

```bash
cargo build --release -p syrnykcast
```

## 3. Run the wizard

```bash
target/release/syrnykcast setup
```

A page on this computer opens in the browser. Enter your domain or choose «Only on this computer», press «Check» and follow the advice. Then press «Save and apply» and «Start the server».

## 4. Create the owner

The wizard shows the first-setup code and a link. Open it and choose a long password. This password gives full access to the site.

## 5. Set up the site

Every further step is in the admin panel (in Ukrainian for now): OBS and encoding under «Трансляція» (Stream), sign-in keys under «Вхід» (Sign-in), bot accounts under «Бот і платформи» (Bot and platforms).

## 6. Check from a phone

Turn off Wi-Fi and open `https://your-domain/check`. It shows whether HTTPS, the chat and the video port work.

## If something is unclear

The `/help` page has help and ready-made prompts for Claude, Gemini, ChatGPT and other assistants.
