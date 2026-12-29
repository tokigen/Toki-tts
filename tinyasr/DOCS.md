# tinyasr (Toki edition)

Speech to text for Home Assistant's Assist with [tinyasr](https://github.com/dkaraush/tinyasr): a small,
dependency-free recognizer (about 65 MB of RAM in use) with small multilingual models — plus optional
household context biasing (rooms, names and device phrases your recognizer should expect), which is what
makes it outperform a generic Whisper setup on a specific home's commands. See
[Household context biasing](#household-context-biasing-toki) below.

## Models

| `model` | languages |
|---|---|
| `en-ru-uk` (default, built in) | English, Russian, Ukrainian |
| `en-es-it-pt` | English, Spanish, Italian, Portuguese |
| `en-fa` | English, Persian |
| `en-km` | English, Khmer |
| `uz` | Uzbek (Latin, Cyrillic, mixed), English |
| `custom` | a tinyasr model file of your own: set `custom_model` to its path under `/share` or `/media` (`.tzf` or `.tzf.gz`) |

Models other than `en-ru-uk` are downloaded once (about 30 MB) when the add-on starts with them, and kept. Home
Assistant is offered the languages of the model in use; after changing `model`, reload the integration (see below).

## Setup

1. Install and start the add-on. Home Assistant finds it: accept the **Wyoming Protocol** integration it offers
   (Settings → Devices & services).
2. Settings → Voice assistants → your assistant → **Speech-to-text**: pick **tinyasr**, and the assistant's language.

Each assistant recognizes in its own language (no language detection).

## Modes

- **`whole`** (default): Home Assistant decides when you have finished speaking (its "Finished speaking detection"),
  then tinyasr transcribes the whole request in one pass. Works on low-power CPUs: on an Intel Celeron N4100 a
  request takes about as long to transcribe as it took to say.
- **`live`**: tinyasr listens while you speak and decides itself when you have finished (below). Needs a CPU that
  keeps up with the audio (a recent desktop or laptop CPU does easily; a Celeron/Atom-class CPU does not: requests
  then take many seconds). Raise `beam` to 4 there for the best accuracy, and keep `low_cpu` on.

After changing `mode`, reload the integration (see below).

## When a request ends (live mode)

By default (`end_of_speech: tinyasr`) the add-on, not Home Assistant, decides when you have finished speaking, and
Home Assistant's own "finished speaking" detection is not used for assistants with tinyasr:

- tinyasr's end-of-turn model judges at each pause whether the sentence is complete. A request ends once it says so
  **and** the pause has lasted `min_pause_seconds`.
- After speech, a pause of `max_pause_seconds` ends the request whatever the model says.
- Nothing said for `no_speech_seconds`: the request ends with no text. No request runs longer than `max_seconds`.
- A pause after a wake word alone ("Alexa." …) does not end the request, for satellites that send the wake word
  along (`wake_words`).

With `end_of_speech: home_assistant`, Home Assistant ends requests as with any other speech to text, and the add-on
only transcribes.

**After changing `model`, `mode` or `end_of_speech`, reload the integration**: Settings → Devices & services → Wyoming Protocol →
tinyasr → ⋮ → Reload (or restart Home Assistant). Home Assistant reads this setting only when it sets up the
service; until the reload it keeps the old one, and with `home_assistant` nobody would end requests early.

## Options

| option | default | |
|---|---|---|
| `model` | `en-ru-uk` | See Models. |
| `custom_model` | | Path of your own model file with `model: custom`. |
| `mode` | `whole` | `whole` or `live` (see above). |
| `beam` | 4 | Beam width of the full pass: 1 is fastest but garbles some commands on the current core; 4 is accurate and still fast on short requests. Context biasing needs at least 2. |
| `threads` | 0 | CPU threads; 0: all cores (at most 8). |
| `end_of_speech` | `tinyasr` | Live mode: `tinyasr` or `home_assistant` (see above). |
| `min_pause_seconds` | 0.7 | Shortest pause that can end a request. |
| `max_pause_seconds` | 1.25 | A pause this long always ends it. |
| `no_speech_seconds` | 8 | Give up when nothing is said. |
| `max_seconds` | 30 | Longest request. |
| `wake_words` | Alexa, Echo, Computer, Amazon, Ziggy (en/ru) | A sentence that is only one of these never ends a request. |
| `low_cpu` | true | Live mode only: cheaper end-of-turn checks and greedy mid-sentence refreshes; the final pass still uses `beam`. Recommended on laptop-class CPUs. |
| `context_enabled` | true | Bias recognition toward your household phrases (below). |
| `context_phrases` | (empty) | Hotword phrases, one entry per line (at most 64 used, in order). |
| `context_file` | (empty) | Path under `/share` or `/media` to a hotword file: one phrase per line, `#` comments allowed. |
| `context_score` | 1.3 | Strength of the context bonus per token (0–5). Raise if names still come back wrong; lower if unrelated phrases start appearing. |
| `debug_logging` | false | Log each request's text and the end-of-turn model's scores. |

## Household context biasing (Toki)

Generic recognizers guess rare words from generic speech, which is how “blinds” becomes “blimes” and
room names come back mangled. This add-on can instead bias beam search toward the phrases your household
actually says: room names, people's names, device names like “Mike's Lamp”.

- **It needs `beam` ≥ 2.** Greedy decoding (beam 1) ignores the context graph; the add-on logs a warning
  if biasing is configured with beam 1. Beam 4 is the default here — beam 2 already fixes some words but
  can still garble others (“Return on the kitchen light” instead of “Turn on…”).
- **At most 64 phrases are used, in order.** Put rooms and names first, devices after. Generate the file
  from your Toki inventory with `tools/generate_hotwords.py` (see the repository README) or write it by
  hand — see `examples/hotwords.example.txt` in the repository.
- `context_phrases` and `context_file` combine (explicit phrases first, de-duplicated), so a short
  built-in list plus a generated file works well.
- Only phrases that encode to 2–12 model tokens can bias; single common words the model already knows
  need no help and are ignored by the core.
- Changes apply on add-on restart; no integration reload is needed (`requires_external_vad` is unaffected).

**Benchmark before you trust it — context biasing can also make recognition worse.** Measured on this
build's fixtures: a single narrow phrase (“kitchen light”) was harmless, but generated files of
16–64 phrases flipped “Turn on the kitchen light” to “Return on…”, and using whole command phrases
(“turn on the kitchen light”) as hotwords produced “The turn on the kitchen light”. The effect is
chaotic per file — no phrase count is universally safe — so treat every list as a hypothesis. Hotwords
work best as rare *noun* phrases the model would otherwise guess (names, rooms, lamps), not as phrases
the model already knows. Start with areas + names only (the generator defaults to 24 phrases), keep
`context_score` at 1.3, and A/B it on your own recordings: the repository's `tools/benchmark.py`
compares servers on a manifest of recorded commands and reports how often the phrase your assistant's
parser needs actually arrives. Add device phrases incrementally, re-running the benchmark, and keep
only what helps. With no phrases configured (the default), biasing is simply off.

## Credits

tinyasr and its models: GPL-3.0-or-later, by Dmitrii Karaush. The models were trained mainly on
[YODAS](https://huggingface.co/datasets/espnet/yodas3) (CC BY 3.0). Voice activity detection:
[Silero VAD](https://github.com/snakers4/silero-vad) (MIT).
