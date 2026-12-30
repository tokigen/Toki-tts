# Changelog

## 0.1.0

- Initial release: Wyoming STT server wrapping sherpa-onnx Parakeet TDT 0.6B v3 int8
  (whole-utterance mode, external VAD). Model baked into the image (offline after install).
- Field-trialed 2026-12-29/30 on the Toki pipeline: zero empty transcripts across the
  short-clip corpus where TinyASR blanked 3/10; median decode 77 ms on short clips
  after last audio chunk (Wyoming), ~230–420 ms on multi-second fixtures.
  RAM ~1.5 GB resident — see DOCS.md before installing on a small host.
