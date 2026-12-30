# tinyasr for Home Assistant — Toki edition ("TokiASR")

A [Home Assistant](https://www.home-assistant.io/) add-on that runs [tinyasr](https://github.com/dkaraush/tinyasr)
as a [Wyoming](https://github.com/OHF-Voice/wyoming) speech-to-text service for Assist, forked from
[nemethhh/tinyasr-wyoming](https://github.com/nemethhh/tinyasr-wyoming) and tailored for
[Toki](https://github.com/tokigen/toki-tts): a fully local, deterministic voice assistant whose parser is
only as good as the transcript it receives.

The difference from a stock TinyASR add-on is **household context biasing**. TinyASR's current core biases
beam search toward explicit hotword phrases (`set_context_phrases`); this build exposes that to Home
Assistant options so the recognizer expects *your* rooms, people, lamps and blinds instead of fighting
them. The phrases that used to come back mangled — “close blimes”, “dam living room”, “Risk closed master” —
are exactly the words a 30 MB model guesses from generic English. With the right household vocabulary
loaded as context, those guesses can be pulled onto the right words before they ever reach the parser.

Biasing is a scalpel, not a shotgun, and this repository is honest about that: on its own fixtures a
single narrow phrase was harmless, while generated files of 16–64 phrases flipped one correct
transcript word (“Turn” → “Return”). That is why the benchmark harness below exists — the claim to
test on your own audio is never “context on = better”, it is which specific phrases earn their place.
Unconfigured (the default), biasing is off and this is a stock TinyASR server on the current core.

[![Add repository to Home Assistant](https://my.home-assistant.io/badges/supervisor_add_addon_repository.svg)](https://my.home-assistant.io/redirect/supervisor_add_addon_repository/?repository_url=https%3A%2F%2Fgithub.com%2Ftokigen%2Ftoki-tts)

Or: Settings → Add-ons → Add-on Store → ⋮ → Repositories → `https://github.com/tokigen/toki-tts`.
Then install **tinyasr**; see its [documentation](tinyasr/DOCS.md).

- amd64 and aarch64 (prebuilt images).
- About 65 MB of RAM in use; the add-on image caps memory at 1 GB.
- Runs on low-power CPUs (`whole` mode, the default); on fast CPUs `live` mode streams and decides itself when
  you have finished speaking.
- Context biasing needs `beam` ≥ 2 (greedy decoding ignores the context graph); the default beam is 4 —
  on the current core, greedy decoding garbles short commands (“Return on the kitchen light”).

## What changed in this fork

- Ported to the current tinyasr core (pinned to `dkaraush/tinyasr@8bdecc4`): single-language sessions,
  `Commit`/`Replace`/`Partial`/`Eou` events, `low_cpu` live mode. The old fork's `wyoming-pause-end`
  branch APIs (`pause_ends()`, `quiet_seconds()`) are gone; turn ending is now tracked here from word
  growth and end-of-turn-head events.
- New add-on options: `context_enabled`, `context_phrases`, `context_file`, `context_score`, `low_cpu`.
- `tools/generate_hotwords.py` builds a prioritized hotword file from a Toki
  `entity_inventory.csv` (areas first, then your `--extra` names, then commandable devices).
- `tools/benchmark.py` compares this server against stock TinyASR and Whisper on your own recorded
  commands: pass rate of the phrase your parser needs, plus latency. See `examples/benchmark.manifest.jsonl`.

**Field trial (2026-12-29, Toki pipeline, whole/beam 4/no context):** decode 88–319 ms after the last
audio chunk on Echo Dot recordings; STT stage ~0.08 s after speech end in the Assist trace, vs
faster-whisper's 0.36–0.66 s — with several Whisper misses/garbles the same session. Downstream
stages (cloud fallback chat answers, BLE device wake-ups) still dominate perceived latency; this
server only owns the STT slice (see `tinyasr/CHANGELOG.md` 0.4.1).

## Second add-on in this repo: Parakeet STT

`parakeet/` is a separate add-on serving NVIDIA Parakeet TDT 0.6B v3 (int8, sherpa-onnx) over
Wyoming. In the same three-way benchmark (identical trimmed audio), Parakeet produced **zero**
empty transcripts where TinyASR blanked 3/10 short clips, matched Whisper's accuracy, and decoded
short clips in 52–136 ms — at ~1.5 GB RAM resident. Released independently on `parakeet-v*` tags
(`.github/workflows/parakeet-release.yml`); see `parakeet/DOCS.md` before installing on a small host.
- Startup validates pauses/beam/context score and warns (instead of silently misbehaving) when context
  biasing is configured with greedy beam 1.

## Development

The Rust server is in `src/`; tests (`cargo test`) need the model files: `make test` fetches them from the pinned
tinyasr commit. `make image` builds the add-on image locally.

```sh
make test                                   # fetch models + cargo test --release
python3 tools/generate_hotwords.py /homeassistant/entity_inventory.csv \
    --extra "Jenn,Mike,Toki" -o hotwords.txt
python3 tools/benchmark.py examples/benchmark.manifest.jsonl \
    --server toki=127.0.0.1:10300 --server whisper=127.0.0.1:10301
```

## Licence

GPL-3.0-or-later, as tinyasr. Credits: tinyasr and its models (GPL-3.0-or-later; trained mainly on YODAS, CC BY 3.0),
Silero VAD (MIT). Test audio: see [tests/fixtures/README.md](tests/fixtures/README.md).
The original Wyoming add-on this fork is based on is by nemethhh; see the changelog for its history.
