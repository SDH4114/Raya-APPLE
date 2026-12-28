# Raya: notes for agents

## Purpose
An assistant that lives on the computer and does things on it, for people who aren't programmers. By voice or one key, on macOS, Windows and Linux, light enough to always be there. MIT, public.

## Status
Active, in development. Version 0.6.0 on `main`, its builds are the pre-release `v0.6.0` on GitHub. The first version (TypeScript terminal agent: `src/`, `tests/`, `website/`, `builtin-skills/`, `install.*`, `package.json`, `.github/workflows/ci.yml` and `pages.yml`) stays in the repository untouched until Haos says otherwise; its description is `docs/first-version.md`.

Not there yet: MCP, Telegram, skills and plugins, signing in with a ChatGPT subscription, scheduled jobs other than reminders, keys and scrolling on Wayland, a signed app for macOS.

## Stack
Rust 2024 (1.92 or newer), Cargo workspace. tao + wry + tray-icon + global-hotkey (window), cpal (microphone), transcribe-cpp (speech, ggml), Supertonic 3 on ONNX Runtime through `ort` (the lively voice, both downloaded), llama.cpp's `llama-server` as a downloaded program (models), uiautomation/windows, atspi/x11rb, objc2 and Accessibility (reading windows), enigo (mouse and keyboard).

## Structure
- `crates/core`: logic without system calls: instant commands, the wake phrase (`wake.rs`), times, screens as text, the step language, what needs a yes, learned chains, undo, memory, reminders, settings.
- `crates/brain`: `chat` (OpenAI-style API), `assistant` (conversation with tools), `drive` (the loop that uses windows), `local` (llama-server and model downloads), `own` (the user's own models, GGUF or MLX), `mlx` (its engine: uv, Python, mlx-vlm), `lively` (what the lively voice is made of), `web`, `services`.
- `crates/hands`: `mac.rs`, `windows.rs`, `linux.rs` with the same functions; `input.rs` (mouse, keyboard, how the user stops her); `picture.rs` (the front window as a small JPEG); `shortcut.rs` (Wayland).
- `crates/voice`: microphone, `standby` (cuts phrases out of what the microphone always hears), `echo` (takes her own voice out of what's heard), `ears` (speech model), `mouth` (speaks, sentence by sentence), `system` (the system's voices), `lively` (the lively one), `numbers` (as words, for it), `player`, `chime`.
- `crates/app/src/ball/`: Raya as a ball on the desktop: `mod.rs` is all the logic and the drawing, one file for each system has the window. Also knows the screens and the mouse for `window.rs`.
- `crates/app/src/choose.rs`: the system's dialog for a model's file or folder.
- `crates/core/src/languages/*.json`: the interface in eight languages besides English and Russian; a test demands that each says everything.
- `crates/app`: the program. `raya.rs` is Raya herself; `Face` is who shows her: `window.rs` + `thinking.rs` + `hearing.rs`, or `terminal.rs`. `page.html` is the whole window. `src/bin/raya-cli.rs` is only for Windows.
- `scripts/`: `mac.sh`, `linux.sh`, `windows.sh` build what people download; `icons.py` draws the icon.
- `docs/benchmarks.md`: every number that a decision rests on. `docs/superpowers/specs/`: the design.

## Architecture
Request → instant command (`core::instant`; those for the window in front go through `Driver::by_hand`) → learned chain (`core::chains`) → model with tools (`brain::assistant`).
The tool `drive` starts `brain::drive`: read the front window as a numbered list → the model picks a step → `core::risk` lets it go, asks, or forbids → `hands` does it → read again. After each step the model is told what changed (`changes`). A picture goes along only when the list says nothing, or when the model asks for one. Success is kept as a chain under the phrase.
Three threads: the window's event loop, thinking (owns `Raya`), hearing. They talk through `news.rs`.
Models run in processes of their own (`llama-server`, and Raya's own program with `--ears <model>` or `--voice <library> <model>`) and end after `restAfter` seconds of quiet, and with Raya, even when she's ended by force (`brain/src/kept.rs`).

## Tried where
- macOS: everything but driving other apps' windows (needs the Accessibility permission), pictures of them (Screen Recording) and a real microphone. Reading was tried on a window of our own. Dragging, menus and the file dialog were tried with made-up events, not with a real mouse.
- Linux: tests, command line, window, local model, driving real apps, repeating what was learned, all in Docker with Xvfb and openbox; the same on Wayland with sway, without X. Firefox, Chrome and Helium on X11, with a made-up shop: by plain commands and by the 4B model. The window: dragging, the file dialog, quitting. The ball: clicks, dragging, its menu, strolling. The Wayland shortcut with the real xdg-desktop-portal and a made-up desktop behind it. x86_64: tests, under emulation. Sound: a whole conversation in a room made of PulseAudio's null sinks, with interruptions, and the lively voice downloaded by clicks. Not tried: a real microphone, tray, the shortcut on X11, GNOME and KDE.
- Windows: tests, command line, a local model and the lively voice (on the processor) in CrossOver; the ball by itself, with its menu, in Wine. Not tried: the window with its dragging and file dialog, driving, sound, a real Windows.

## Commands
```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
cargo run --release -p raya                      # the window
cargo run --release -p raya -- status            # the command line
cargo run --release -p raya-brain --example drive -- middle [one|lines] [app]   # a model drives made-up apps; needs `raya setup` first
cargo run -p raya-hands --example look -- Calculator          # how a window looks to a model
cargo run -p raya-hands --example press -- 7 8 =              # presses things in the front window, without a model
cargo run -p raya-hands --example see -- window.jpg           # what a model would see of it
cargo run --release -p raya-voice --example overhear -- model.gguf ru,en a.wav   # sound files as if they were said in the room
scripts/mac.sh | scripts/linux.sh | scripts/windows.sh        # add `test` to the last two for clippy and the tests; PROCESSOR=x86_64 or aarch64 for Linux
cargo run --release -p raya-voice --example interrupt -- model.gguf ru her.wav stop.wav   # somebody speaks over her
cargo run --release -p raya-voice --example say -- <ONNX Runtime> <model folder> ru F1 out.wav "Привет!"
cargo run --release -p raya-brain --example choose -- small  # which tool a model reaches for
```
`RAYA_HOME=<folder>` keeps trials away from the real `~/.raya`. On this Mac `cargo` may need `cargo +stable`.

## Conventions
- Plain words for names and comments; comments say why. Lines up to 140 (`rustfmt.toml`).
- Messages are written in English where they arise; the Russian ones are in `app/src/words.rs`. What Raya says herself is chosen with `say(russian, english)`. She speaks of herself in the feminine.
- Tests sit in the file they test, need no network, no model and no clock.
- The page inserts text only with `textContent`, never as HTML.

## Decisions
- Models in separate processes: only the end of a process gives memory back for certain, and ggml of the two kinds can't be in one program.
- The 2B model never drives windows, the 4B one takes one action at a time, services write several steps at once. Measured, see benchmarks.
- The user's own words go along with the goal (`with_words`): told only "type hello from Baku", the 4B model typed "hello".
- A no ends the answer (`Refused`). Told of it as of a failure, the 2B model asked eight times in other words.
- Models that aren't given tools any more are told so (`ENOUGH`), or the 2B one writes calls into its answer.
- When the model program ends at the start, it's started again without the graphics card.
- Told in words not to, the 4B model still put things into a basket and went on to "Buy". So `risk::is_unasked` forbids it unless the request speaks of buying.
- Enter is judged by where the text went (`cursor` in `drive.rs`), not by where the focus was when the window was read: otherwise a comment went out without a yes.
- "Send" and "press Enter" said by the user are the yes themselves; a button named by the user that can't be taken back still asks.
- A 2B model says first only what sort of request it is (`SORTING`), and the tool is called for it. Given all the tools, it answered that it can't.
- What went wrong with a tool is said as it is, not told to a small model (`use_tool` in `driver.rs`): in its words every failure became "I can't do that".
- "Play … on YouTube" needs no model (`watch` in `instant.rs`, `web::video`). Likes, subtitles and "the next one" are about the open page and go to a model.
- She speaks as soon as a sentence is written: `Sound::Answer` comes in pieces, and `Mouth::add` drops them once she was told to stop. A "stop" that also stopped the work is answered with silence.
- While she speaks, a stop word is heeded without her name, anything else only with it. Her own words in what's heard don't count (`cuts_in`).
- The voice is never shipped, only downloaded: its licence binds who uses it.
- GGUF through llama.cpp is the default. MLX was slower here and said more often that it was done when it wasn't.
- A model that repeats itself with no effect is left with two choices, `done` and `fail`. This took the 4B one from 4 to 6 of 6. Only `done` is learned.
- Learned keys and typing are tied to the app they were learned in, and wait up to 4 s for its window: otherwise they'd land in whatever is in front.
- The mouse counts as taken after three looks in a row away from where Raya sent it: a pointer arrives a little later than it's sent.
- GigaAM hears Russian and English better and faster than Whisper; Whisper is for other languages.
- The language to answer in stands at the end of each request (`with_words`, `about`): in the instructions only, the 4B model answered 3 of 8 Russian ones in English.
- Where a verb comes last (Turkish, Azerbaijani) the example in the window has its “…” in the middle, and the cursor goes there. All four examples have to work without a model in every language (`the_examples_in_the_window_work`).
- Raya is an ordinary app: an icon in the Dock or taskbar, menus, a window that stays open when another app is in front. Closing it leaves her waiting; "Quit" is in the settings, the menus and on the ball. Started with the computer (`--quiet`) she opens no window. While she works the window is small, on top, and never takes the keyboard.
- The ball stays exactly where it's put, and comes back there after a stroll: Haos didn't want it to stick to the edges.
- Reading windows through accessibility, not pictures: small models can use it, and it costs little.
- Text from the web, files or windows is never an instruction. After reading any, opening an unknown address or running a command asks first (`driver.rs`, `has_read`).
- No code from OpenUltron (Apache 2.0) or others: ideas only. Speech follows Outloud, Haos's own MIT project.
- `~/.raya` keeps the first version's formats for `USER.md` and `scheduled.json`.

## Gotchas
- macOS ties Accessibility and the microphone to the signature, and an ad-hoc one changes with every build. So `scripts/mac.sh` gives the app a requirement that names only its identifier. A build made otherwise loses its permissions.
- macOS puts its question about Accessibility once and then refuses without a word, about Screen Recording (macOS 27) never. An entry of an older build stays switched on in the list and counts for nothing. So `ask_for` in `mac.rs` removes the old entry (`tccutil reset`, only Raya's own), asks, and always opens the settings at the right place.
- Without the menu bar in `window.rs` (`bar`) not even ⌘C and ⌘V work in the window on a Mac.
- On a Mac only a program that handles the click itself may ask the system to move its window, and the page is another process: so the page sends where it's held, and `drag` moves the window itself. Elsewhere `drag_window` does it.
- A GTK menu needs a click to know where to open; by the time the ball asks for it the click is over (`popup_easy`).
- Several models in one folder: the first `mmproj` file isn't the right one for all, and with another model's eyes llama-server ends at the start (`with_eyes` in `own.rs`).
- `ort` lets the runtime choose where to compute, and on a Mac that is CoreML: 8 s at each start. So `PreferCPU`. Its waiting threads are told not to spin, or the speech model gets no processor.
- The hearing thread takes one phrase at a time: without a graphics card there is always another by then, and everything else would wait.
- A trial without sound servers of its own plays aloud on this computer. In Docker PulseAudio with null sinks makes a room.
- macOS gives exact zeros, not an error, when the microphone isn't allowed.
- The first start of the speech model takes about 5 s while Metal compiles; it's done once, right after the download.
- In `driver.rs` the driver sits in a `RefCell` shared by the tools and the answer: don't hold a borrow across `conversation.reply`.
- llama.cpp's Linux builds need glibc 2.38 (Ubuntu 24.04, Debian 13, Fedora 40). `prepare` tries the engine before it downloads a model.
- On Linux an app calls itself by its program ("gnome-calculator"); `called` in `linux.rs` gives the menu's name. In GTK what's on a tab is inside the tab.
- Firefox on Linux: every part of a page has an action, only the name of the first (`GetName(0)`) tells whether it's a click. Asked for more text than there is, it gives none. What's chosen in a drop-down is in the attribute `valuetext`, and its items are in the window, not in the page.
- GTK 3 never makes a window smaller that can't be resized, unless `set_size_request` says so; and X11 desktops give the keyboard only to a window that knows the server's time (`take_keyboard`).
- enigo on macOS finds no letters in a Russian layout: shortcuts go by the key itself (`key_of`).
- The MLX server answers `/v1/models` before the model is loaded; `/health` is what counts.
- GTK 4 doesn't say where things are (all zeros), so they are pressed and written into through AT-SPI, not with mouse and keyboard (`press`, `write` in `linux.rs`). On Wayland this goes for every app, and Enter is the only key (`has_mouse_and_keys` is false).
- An app's actions come in any order: only those called like a click are ever used (`PRESSES`). The menus of GTK 4.14 have items without names; nothing can be done about it.
- Windows can only be read on Wayland if the seat has a keyboard: without one no window counts as active (`wtype` gives a trial desktop one).
- Windows proves who the user is to any server whose folder is looked at: paths that start with `\\` are refused.
- In CrossOver Vulkan writes nonsense: set `GGML_DISABLE_VULKAN=1`. There is no WebView2 there, so the window can't be tried.
- tao on Linux doesn't wake at the time of `WaitUntil`: `wake_at` in `window.rs` does. The window's loop comes by several times for each picture, so the ball keeps its own `Pace`.
- Chromium looks only when it starts whether somebody wants to read it (`IsEnabled` on Linux). So Raya's window switches it on at once (`get_ready`), and `is_too_early` tells when a browser was there before. What's chosen in its drop-downs is known only through `Selection`.
- When Raya's own window is in front, `active` in `linux.rs` gives the one beneath: the model has to know which app the user means.
- Chrome crashes when whoever reads it is gone in the very moment it opens a page: the command line stays 300 ms longer (`terminal.rs`).
- Never test with requests that could message a person.
