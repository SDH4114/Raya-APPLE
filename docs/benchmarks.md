# What was measured

MacBook Pro M3 Pro, 18 GB, macOS 27. llama.cpp b13747, Q4_K_M, context 8192, thinking off, temperature 0. 2026-12-28.

## Which local model can do what

| | Qwen3.5 2B | Qwen3.5 4B |
|---|---|---|
| Choosing the right tool (6 requests, Russian and English) | 6 of 6 | not measured |
| Driving, several steps at once in the step language (3 windows) | 0 of 3: it writes out every example | not measured |
| Driving, one action at a time as a tool call (10 windows) | 3 of 10 | 7 of 10 |
| Time for one action | 0.8 s | 1.5 s |
| Memory of the process | 1.7 GB | 3.3 GB |
| Start, files already in the system's cache | 0.6 s | 1.7 s |

The very first start took 13.8 s.

Whole requests in made-up apps (`crates/brain/examples/drive.rs`; six requests, from "write a note" to "turn on dark mode"):

| | Got there | Time |
|---|---|---|
| 4B, one action at a time | 6 of 6 | 3–7 s |
| 4B, several steps at once | 4 of 6 | 1.5–9.5 s |
| 2B, one action at a time | 2 of 6, and three times it said that it had when it hadn't | 1.5–4 s |

The first row was 4 of 6 until a model that repeats itself was made to say what came of it. All six are then repeated without a model. Of two requests that couldn't be done there, the 4B model called neither done (the 2B one both).

What the 4B model can't do: press 7 × 8 = on a calculator, 0 of 2, made up or real. It presses the right buttons in the wrong order. Making it name the button along with its number changed nothing but the time.

Small models reach for no tool even when they should: "I can't control YouTube directly". So a 2B one is first asked only what sort of request it is, one line among eight (`SORTING` in `assistant.rs`). Sixteen ordinary requests (`examples/choose.rs`), then sixteen others that nothing was fitted to:

| Right tool, right words | Given all the tools | Sorting first | The other sixteen |
|---|---|---|---|
| Bonsai 2 2B | 5 | 13 | 13 |
| Qwen3.5 2B | 7 | 16 | 14 |
| Qwen3.5 4B, not sorted | 14 | — | 16 |

Said politely ("Ты можешь написать письмо в почте?") a request was still taken for talk, and one in three times "close this tab" was too. With an example of a polite request, and sorting without chance (temperature 0), two rounds come out the same to the letter: Qwen3.5 2B 36 of 38, Bonsai 2 2B 33 of 38. Three of Bonsai's five misses are about YouTube, which needs no model any more: "включи Lofi Girl на ютубе" plays the first video found in 1.0 s, "включи видео на YouTube" opens the site at once.

The commonest "I can't control YouTube" wasn't the model's doing: it wrote the name with capitals, the list of sites has small letters, and it was told that there is no such site.

A tool that failed is no longer told to a small model: it made "I can't open websites" of a browser that hadn't started. What went wrong is said as it is.

A real app: Ubuntu 24.04 in Docker (processor only, 12 cores of an M3 Pro), Mousepad, "open Mousepad and type: …":

| | Time |
|---|---|
| The first time, by the 4B model, its start included | 36 s |
| Again with other words, by what was learned | 1.6 s |
| Reading a window (Mousepad, Calculator) | 0.05–0.07 s |

The same on Wayland (sway): 36 s and 1.3 s.

What a request loses on its way from the first model to the steps, five requests with a text to write ("open Notes and type: hello from Wayland"), 4B, one action at a time:

| | The right text was written |
|---|---|
| Only the goal, in the first model's words | 2 of 5, with keys and without |
| And the user's own words | 5 of 5, with keys and without |

Answering in words once tools are over, four requests after three failed calls, three times each. Bad: a call written into the answer, or nothing:

| | 2B | 4B |
|---|---|---|
| No tools offered any more | 7 of 12 bad | 0 |
| Tools offered, `tool_choice: none` | 12 of 12 bad | 7 of 12 bad |
| No tools, and told so | 0 | 0 |

Seeing: 4B with its projector (Q8), a picture 768 points wide, "where is …" in 12 made-up windows: 11 of 12 pointed at the right thing, 2.85 s for one.

GGUF against MLX, the 4B model at 4 bits, the six requests above and two on the calculator, plus two that can't be done:

| | Got there | Time | Said to be done when it wasn't |
|---|---|---|---|
| GGUF, llama.cpp | 6 of 8 | 4–7 s | 0 of 2 |
| MLX, mlx-vlm 0.8.6 | 7 of 8 | 9.5–17 s | 2 of 2 |
| MLX with its prompt cache | 6 of 8 | 8–12 s | 2 of 2 |

So GGUF stays the default. MLX is there for those who want it.

Memory of the 4B model with its projector, beyond the file itself (macOS's "footprint"), after six requests of about 3,000 words and one picture:

| | |
|---|---|
| llama.cpp's own limits | 2.6 GB |
| `--cache-ram 256 --ctx-checkpoints 2`, as Raya starts it | 1.35 GB |

## A browser

Firefox in Ubuntu 24.04 (Docker, X11) with a made-up shop that writes down every click.

| | |
|---|---|
| Reading the page | 0.04–0.05 s |
| A plain command ("нажми Найти", "напечатай …", "новая вкладка"), without a model | 12 of 12, 0.5–0.7 s each; before “Купить” she asked |
| The 4B model: find a book, put one into the basket, choose the delivery, write a comment | 4 of 4, 10–19 s each; before sending the comment she asked |

The same shop in Chrome and Helium (Chromium, aarch64), with the 4B model:

| | Chrome | Helium |
|---|---|---|
| Write a comment; before sending she asked | done, 17 s | done, 14 s |
| Put one into the basket | done, 13 s | done, 13 s |
| Choose the delivery from a drop-down | done, 23 s | done, 16 s |
| Find a book with the shop's own search | no: she looked on the web | no: she looked on the web |

A browser that was open before anything wanted to read it gives nothing until it's opened again. She says so, in both.

The same shop made up in `drive.rs`, together with the requests above: 9 of 11, all but the two on the calculator, and neither of the two hopeless ones was said to be done.

At first the model got one of three right. What helped, in order: telling it what each step had changed; telling it where the cursor is; forbidding it to buy or to fill the basket unless that was asked for. Told so in words only, it did it all the same.

So: the 2B model answers and uses tools but never drives; the 4B one drives one action at a time; services write several steps at once, which hasn't been tried with a real service yet. The apps are made up and the requests few: enough to rule the 2B model out, not to promise anything for real windows.

## The language of the answer

Eight requests in Russian that need tools or a window, 4B. Counted: answers in Russian.

| | |
|---|---|
| The instructions say to answer in the user's language | 5 of 8 |
| So do the descriptions of the tools | 6 of 8 |
| The request itself names the language | 8 of 8 |

In the browsers above, with the whole program: 8 of 8. A small model forgets what stood far above, and follows what stands last. What it still gets wrong is the thing itself: it called the book a song.

## Speech

Ten short requests (7 Russian, 3 English), spoken fast by the system's voices, with noise at 8 dB. All three understood the same phrases without noise nearly perfectly.

| | GigaAM Multilingual v2 | Whisper Large v3 Turbo | Whisper Small |
|---|---|---|---|
| Requests understood well enough to carry out | 8 of 10 | 5 of 10 | 2 of 10 |
| Time for one, after the first | 0.05–0.2 s | 0.8 s | 0.2–0.3 s |
| File | 465 MB | 536 MB | 172 MB |

GigaAM got six of the seven Russian ones word for word and wrote “хрон” for “хром” in the last. It knows 21 languages; for the rest there is Whisper Turbo. Synthetic voices aren't people: how it does with a real microphone still has to be tried.

Being called, with synthetic voices in quiet: "Эй, Рая" 3 of 3, "Hey Raya" 6 of 6 (two voices), and never by mistake in three sentences that sound a little like it ("мы с Раисой", "в раю", "the rays of the sun"). A phrase takes 0.1–0.3 s to understand.

The four to choose from, on the ten requests with noise at 8 dB:

| | GigaAM Multilingual v2 | GigaAM v4 | Parakeet v3 | Whisper Turbo |
|---|---|---|---|---|
| What it got wrong | one or two of ten | a word in three (“Бату”), and it drops the name in 2 of 7 | more in Russian; the best at an English “Raya” | five of ten |
| Time for one | 0.05 s | 0.02 s | 0.05 s | 0.75–1.3 s |
| Memory | 152 MB | 133 MB | 258 MB | 212 MB |

## Being interrupted

Her own voice is taken out of what the microphone hears (`echo.rs`). 38 real recordings of loudspeakers from Microsoft's AEC-Challenge that nothing was fitted to, with a word said over them; how often it's found:

| | "Стоп", as it was | cleaned | "Хватит", as it was | cleaned |
|---|---|---|---|---|
| As loud as the loudspeaker | 15 | 26 | 20 | 30 |
| 6 dB softer | 7 | 19 | 8 | 23 |
| 12 dB softer | 4 | 11 | 4 | 12 |

The whole program in Docker without a graphics card, in a room made of sound servers, while she speaks and the answer is still being written. Someone says for 1.3 s "Рая, стоп", as loud as she: silent 0.9–2.1 s after its beginning, 4 of 4, and the model stops writing. "Рая, который час?" over her: answered 3 of 3. Other talk doesn't stop her.

What it took: a look at the last 2 s instead of 3 (0.29 s instead of 0.44 on five cores, and the same found), one look at a time so that what she's to say next doesn't wait behind them (there were gaps of 3–5 s), and listening to the beginning of a phrase by itself, where the name is.

## The lively voice

Supertonic 3 on ONNX Runtime 1.32, processor only.

| | |
|---|---|
| A sentence of 2–4 s | 0.35–0.75 s |
| From nothing to the first sentence | 0.8 s; with CoreML, which the library takes by itself, 8.7 s each time |
| Memory | 0.43–0.5 GB, given back after five quiet minutes |
| Download | 440 MB on a Mac, 412 on Linux |

Understood by Whisper when a sentence with a number is read, 13 numbers in each language. A number that Whisper wrote as a word counts as wrong, so 13 can't always be reached:

| | ru | en | de | fr | es | it | pt | tr | uk |
|---|---|---|---|---|---|---|---|---|---|
| Figures | 10 | 10 | 8 | 7 | 10 | 9 | 10 | 10 | 9 |
| Written out by `numbers.rs` | 12 | 11 | 10 | 9 | 11 | 11 | 12 | 12 | 11 |

"18:45" came out as "8.45", now it's right. She begins to speak after the first sentence is written, not the last: with a model that writes eight words a second and an answer of eight sentences, 1.7 s after the request instead of about 8.

## Raya herself

| | First version (TypeScript, Node 22) | Now |
|---|---|---|
| `raya --version` | 0.35 s, 132 MB | under 0.02 s, 8 MB |
| "What time is it", a reminder, undo, from the command line | a model's answer | 0.01–0.02 s |
| Waiting in the menu bar, window closed | — | 26 MB, 0 % of the processor, no wake-ups in 3 s |
| Download | 181 MB of `node_modules` | 5.4 MB (macOS), 18 MB (Windows, with Vulkan's shaders) |

The ball on the desktop, on the Mac:

| | |
|---|---|
| Memory it adds | 2 MB |
| Processor while it rests | 0 % |
| Processor while it rolls, a few seconds a minute at most | 19 % of one core, 60 pictures a second |

The white dot follows the mouse: 0.3 % of one core with the mouse at rest, on the Mac.

It took 45 % at first: the window's loop came by three times for each picture, and each time it was drawn.

Memory in the menu bar is macOS's "footprint". The very first start of a new build takes about 0.5 s while macOS checks it.
