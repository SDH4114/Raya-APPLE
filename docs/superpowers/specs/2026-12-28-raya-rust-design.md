# Raya: a light assistant that runs the computer

## Why
Raya began as a terminal agent in the manner of OpenClaw and Hermes. Haos wants something else: an assistant that lives on the computer, does things on it, and that anyone can use by voice or with one key. It must be light: little memory, no load while idle.

## Goals
- One program for macOS, Windows and Linux. No Node, no Python.
- Hold a key and talk, or tap it and type.
- Works without the internet and without a key; a stronger model can be connected.
- Idle: under 40 MB of memory and next to no processor time. Measured: 26 MB on macOS.
- Anything that sends, buys or deletes is asked about first. Esc twice stops everything.

## Not goals
- A coding agent. Plan/Build, diffs and characters stay in the old TypeScript version. **Assumed, not confirmed by Haos**: nothing of the old version is deleted until he says so.
- Code from OpenUltron (Apache 2.0). It is read for ideas; Raya stays MIT.

## Approaches
1. **New, in Rust** (chosen). One file, least memory. What is worth keeping has to be ported.
2. TypeScript with Rust for voice and hands. Quicker, but Node stays in memory: 132 MB for `raya --version`.
3. A fork of OpenUltron. Everything at once, but heavy, drives only Windows, and is a copy.

## How it works
Request → instant commands → learned chains → a model.

- **Instant commands** (`core::instant`): volume, apps, timers, reminders and the like in ten languages, with no model. The whole phrase has to match; anything longer goes on.
- **Learned chains** (`core::chains`): when a model drove an app successfully, its steps are kept under the phrase. Next time they run without a model. A step that no longer fits drops the chain and the model takes over.
- **Models** (`brain`): any server with an OpenAI-style API. Without one, Raya runs llama.cpp's own server with Qwen3.5 2B or 4B.
- **Being called** (`core::wake`, `voice::standby`): off until the user turns it on. Phrases are cut out of the sound by loudness, and only those are given to the speech model; what doesn't begin with her name is forgotten.
- **Driving** (`brain::drive`): the front window is read through the system's accessibility interface as a numbered list. A picture is taken only when the list says nothing or the model asks: a step with one takes about twice as long. The model answers with one step per line, and each runs as soon as its line is complete.

## Decisions
- **Models live in processes of their own** and end after a quiet spell, so their memory really goes back to the system. It also keeps the two copies of ggml (speech and llama.cpp) apart.
- **Speech recognition** follows Outloud, Haos's own MIT project: `transcribe-cpp` with GGUF models.
- **Raya speaks with the system's voices** until the user wants a lively one: nothing to download, nothing in memory. The lively one (Supertonic 3) was chosen because it speaks 31 languages, runs on a plain processor and is small; its licence forbids some uses, so it's downloaded from its maker, not shipped.
- **The window is a system web view that exists only while open.** Tray and shortcut cost little.
- **`~/.raya` keeps its formats** for memory and reminders, so the old version's data carries over.
- **Undo is a journal of opposites**: each change writes down what would reverse it. What can't be reversed is said to be so.

## Order
1. Core, instant commands, local model and API. Done.
2. Hands: macOS, Windows, Linux. Done; what was tried where is in `AGENTS.md`.
3. Voice. Done; a real microphone hasn't been tried.
4. Tray, window, first start. Done.
5. Learned chains, undo, rehearsal, saving power. Done.
6. Memory and reminders are ported. MCP, Telegram and other scheduled jobs are not.
7. The wake phrase, pictures of windows, commands for the window in front, MLX and the user's own models, and a new look of the window. Done in 0.3.0.
8. Eight more languages for the window and the commands, Chrome and Helium, and the ball on the desktop. Done in 0.4.0.
9. An app like others: a window that can be moved and stays there, an icon in the Dock, menus, quitting from everywhere; a ball that lies where it's put; the user's own model by a file dialog or a search. Done in 0.5.0.
10. A voice assistant one can talk with: she's silent at "Raya, stop" while she talks, answers what's asked over her voice, speaks while the answer is still being written, and may have a lively voice. A choice of speech models, small models that use tools, a dot that follows the mouse. Done in 0.6.0.
11. Installers and README are done. Website and the repository's name wait for Haos.

## Limits known now
- A 2B-4B model is enough for commands and questions, not for long chains of clicks.
- Wayland has no global shortcuts of the usual kind: they go through the desktop's portal, which not every desktop has.
- There is only a Mac here. Linux is tried in Docker, with a real desktop and real apps. Windows is checked in CrossOver and Wine, the ball too but not the window, until someone runs it for real.
- The eight translations were written by a model, and no native speaker has read them yet.
