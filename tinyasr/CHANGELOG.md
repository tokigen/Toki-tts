# Changelog

## 0.4.1

- Docs/packaging only (code unchanged from 0.4.0). Records the first field trial on the
  Toki pipeline (2026-12-29): whole mode, beam 4, no context biasing, via a manual
  Wyoming entry. Measured on Echo Dot audio: decode 88–319 ms after the last chunk;
  STT stage ~0.08 s after speech end in the pipeline trace, vs faster-whisper
  0.36–0.66 s (plus Whisper misses/garbles the same session). Context biasing remains
  opt-in and benchmark-gated — in testing, generated 16–64 phrase files flipped a
  correct fixture word while a single narrow phrase was harmless.

## 0.4.0

- Fork for Toki (`tokigen/toki-tts`): ported to the current tinyasr core (pinned
  `dkaraush/tinyasr@8bdecc4`; single-language fallible sessions, `Commit`/`Replace`/`Partial`/`Eou`
  events, `low_cpu` option). Turn ending no longer uses the removed `pause_ends()`/`quiet_seconds()`.
- Household context biasing: new `context_enabled`, `context_phrases`, `context_file` and
  `context_score` options (needs `beam` ≥ 2). At most 64 phrases, in order.
- Default `beam` is now 4: on the current core, greedy (beam 1) and beam 2 garble short commands
  (“Return on the kitchen light”, «свідсоло»); beam 4 transcribes the fixtures correctly for ~0.1 s.
- New `low_cpu` option (default on) for live mode.
- Startup validation of pause bounds, beam and context score; a warning when context biasing is
  configured with greedy beam 1, and when the context file cannot be read.
- Models load streamed from disk (`Models::load_file`) instead of held whole in RAM; add-on memory capped at 1 GB.

## 0.3.0

- Any tinyasr model: new `model` option (`en-ru-uk` built in; `en-es-it-pt`, `en-fa`, `en-km`, `uz` downloaded once
  on first start; `custom` with `custom_model`, a `.tzf` or `.tzf.gz` under `/share` or `/media`). Home Assistant is
  offered the model's own languages.

## 0.2.0

- New `mode` option, `whole` by default: Home Assistant ends the request, then tinyasr transcribes it in one pass.
  Works on low-power CPUs (tested on an Intel Celeron N4100, about 1x the request's length). `live` is the 0.1.0
  behaviour, for CPUs fast enough to keep up.
- `threads: 0` (default): all cores, at most 8. Default `beam` is now 1.
- A beam search that finds no words is retried greedy.

## 0.1.0

- First release: tinyasr `en-ru-uk` as a Wyoming speech-to-text service, end of speech by tinyasr's end-of-turn head.
