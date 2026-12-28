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

So: the 2B model answers and uses tools but never drives; the 4B one drives one action at a time; services write several steps at once. Ten windows are few, and all were made up: enough to rule the 2B model out, not to promise anything for the 4B one.

## Speech

Ten short requests (7 Russian, 3 English), spoken fast by the system's voices, with noise at 8 dB. All three understood the same phrases without noise nearly perfectly.

| | GigaAM Multilingual v2 | Whisper Large v3 Turbo | Whisper Small |
|---|---|---|---|
| Requests understood well enough to carry out | 8 of 10 | 5 of 10 | 2 of 10 |
| Time for one, after the first | 0.05–0.2 s | 0.8 s | 0.2–0.3 s |
| File | 465 MB | 536 MB | 172 MB |

GigaAM got six of the seven Russian ones word for word and wrote “хрон” for “хром” in the last. It knows 21 languages; for the rest there is Whisper Turbo. Synthetic voices aren't people: how it does with a real microphone still has to be tried.

## The first version

`raya --version`, TypeScript on Node 22: 0.35 s, 132 MB.
