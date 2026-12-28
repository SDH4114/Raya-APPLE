# Raya

An assistant that lives on your computer and does things on it. Say "Эй, Рая" or "Hey Raya", hold a key and talk, or tap it and type.

She works without the internet and without an account: the models that listen and think can run on your own computer. macOS, Windows and Linux; Russian, English, Ukrainian, Azerbaijani, Turkish, German, French, Spanish, Portuguese and Italian.

> Raya is still in development. This is the new version, written in Rust; the first one, a terminal agent in TypeScript, is still in this repository: [docs/first-version.md](docs/first-version.md).

## Download

[Raya 0.6.0](https://github.com/SDH4114/Raya-APPLE/releases/tag/v0.6.0), an early build:

| | |
|---|---|
| macOS 13 or newer, Apple's chips | [Raya-0.6.0-mac.zip](https://github.com/SDH4114/Raya-APPLE/releases/download/v0.6.0/Raya-0.6.0-mac.zip) |
| Windows, x86_64 | [Raya-0.6.0-windows.zip](https://github.com/SDH4114/Raya-APPLE/releases/download/v0.6.0/Raya-0.6.0-windows.zip) |
| Linux, x86_64 | [Raya-0.6.0-linux-x86_64.tar.gz](https://github.com/SDH4114/Raya-APPLE/releases/download/v0.6.0/Raya-0.6.0-linux-x86_64.tar.gz) |
| Linux, aarch64 | [Raya-0.6.0-linux-aarch64.tar.gz](https://github.com/SDH4114/Raya-APPLE/releases/download/v0.6.0/Raya-0.6.0-linux-aarch64.tar.gz) |

The builds aren't signed by a registered developer, so the system warns at the first start. On a Mac: System Settings → Privacy & Security → "Open Anyway". On Linux unpack it and run `install.sh`.

## What she does

- **Simple things at once, without a model**: apps and sites, volume, music, reminders and timers, "what time is it", things to remember. 0.02 s. "Включи lofi на ютубе" plays the first video found, in a second.
- **Works with your hands full**: "новая вкладка", "прокрути вниз", "нажми Найти", "напечатай буду в семь", "отправь", in the window in front. No model is needed for that either.
- **Talks with you**: she begins to speak while the answer is still being written. Say "Рая, стоп" over her and she's silent at once; ask something else over her and she answers that. After an answer she listens for a few seconds without her name. Her voice is the system's, or a lively one that you download once: ten to choose from.
- **Is always at hand**: a small blue ball lies on the desktop, wherever you put it. Click it and talk, drag it where you like, right-click it for everything else. Its white dot follows your mouse. Now and then it rolls off a little and comes back; while she works it goes along to where she clicks. It can be told to stay put, or to go. Her window can be dragged by any free place and stays where you leave it.
- **Uses apps and the browser for you** (Chrome, Helium and others made from Chromium, Firefox): reads the front window and clicks and types, one step after another. Where a window tells nothing about itself, she looks at a picture of it. What worked once she repeats next time without a model.
- **Answers and looks things up** on the web. Runs commands and writes files too, after showing you what.
- **Takes it back**: "верни как было" or "undo" reverses what she changed. Clicks in apps she can't reverse, and says so.
- **Asks first** before anything is sent, bought or deleted, and shows what is about to go out. A spoken "да" or "yes" is enough. She buys nothing that you didn't ask for, and never types passwords. Esc twice, or taking the mouse, stops her; on Wayland, where she has neither, the stop button does.
- **Stays light**: 26 MB while she waits. Models leave memory after five quiet minutes. On battery she chooses the smaller one.

Try: "Эй, Рая, открой WhatsApp", "напомни через 20 минут проверить духовку", "громкость 40", "what's the weather in Baku", "включи lofi на ютубе".

## First start

Raya offers one button that downloads what suits your computer. Then hold **Ctrl + Shift + Space** and talk, or tap it and type. The keys and the models can be changed in the settings.

Closing the window leaves her waiting. To quit: ⌘Q on a Mac, or "Quit Raya" in the settings, in the menu of the ball and in that of the icon in the menu bar or tray.

"Эй, Рая" is off until you turn it on: the microphone then listens all the time. What it hears is understood on your computer and thrown away; nothing is kept or sent.

| | Download | Memory while thinking | |
|---|---|---|---|
| Smart (Qwen3.5 4B) | 3.1 GB | 3.5 GB | answers, sees the screen, does simple things in apps |
| Quick (Qwen3.5 2B) | 1.3 GB | 1.7 GB | answers, opens apps, sites and videos, but does nothing inside them |
| Speech (GigaAM Multilingual v2) | 0.5 GB | 0.2 GB | Russian, English and 19 more languages; for others, such as Ukrainian and Turkish, she takes Whisper, 0.5 GB |

What understands speech can be chosen too: the best for Russian and English, one for a hundred languages, a light one for slow computers, one for the languages of Europe, or a GGUF file of your own.

The lively voice is [Supertonic 3](https://huggingface.co/Supertone/supertonic-3) by Supertone, 0.4 GB, and 0.5 GB of memory while she talks. It speaks without the internet. Raya downloads it from its maker when you ask for it; its licence, OpenRAIL-M, forbids among other things passing its voice off as a real person's. There is none for Macs with Intel's processors, and Windows needs the Visual C++ runtime for it.

Your own model works too: any GGUF, and on Macs with Apple's chips any MLX one. In the settings, choose the file on this computer, or search Hugging Face there and download one; the sizes are shown before. For MLX she sets up its engine first (0.9 GB).

A service can think instead: OpenRouter, OpenAI, Claude, Gemini, DeepSeek, Groq, or any server with an OpenAI-style API. It's the stronger choice for long tasks in apps. Then your requests and the text of the windows she uses go to that service; sound never does.

On macOS she asks for the microphone, for Accessibility once she should use an app, and for Screen Recording once she has to see one. The last two are switched on in the system's settings, which she opens at the right place; if she isn't on the list there, add her with "+". Pictures of the screen are made small, stay in memory and are gone after the answer. On Linux models on the computer need Ubuntu 24.04, Debian 13, Fedora 40 or newer.

Browsers find out only when they start that somebody wants to read them. On Linux, one that was open before Raya first ran has to be closed and opened again; she says so.

On Wayland no program gets the mouse and keyboard, and there is no ball. Raya asks the apps themselves to press and to write, which works in those that support accessibility; key combinations and scrolling don't. The shortcut comes from the desktop (KDE, Hyprland, GNOME 48 or newer). On others, add one for `raya --listen` in the system's settings.

The small models have limits: a note, a search in a shop or a setting works, a calculation on a calculator's buttons doesn't.

## Command line

```
raya                      her window
raya what time is it      does what you say
raya chat                 talks in the terminal
raya setup                downloads a model
raya setup maker/model    uses a model of your own (GGUF or MLX)
raya connect openrouter   uses a service; the key is asked for
raya status               what she uses
raya help                 everything else
```

On Windows it's `raya-cli`.

## Build

Needs [Rust](https://rustup.rs) 1.92 or newer, CMake and a C++ compiler. On Linux also `libgtk-3-dev libwebkit2gtk-4.1-dev libasound2-dev`.

```bash
cargo run --release -p raya            # her window
cargo test --workspace

scripts/mac.sh                         # dist/Raya-<version>-mac.zip
scripts/linux.sh                       # dist/Raya-<version>-linux-<processor>.tar.gz, in Docker
scripts/windows.sh                     # dist/Raya-<version>-windows.zip, on a Mac with mingw-w64
```

## Where things are

`~/.raya` (or `RAYA_HOME`): settings, keys, memory, reminders, what she learned, and the models. Reminders and memory of the first version are read as they are.

How fast and how good it all is, with the numbers: [docs/benchmarks.md](docs/benchmarks.md).

## License

[MIT](LICENSE)
