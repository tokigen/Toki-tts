# Parakeet STT (TokiASR)

Speech to text for Home Assistant's Assist with NVIDIA's **Parakeet TDT 0.6B v3**
(int8 ONNX via sherpa-onnx), served over the Wyoming protocol. The model detects
among 25 languages itself; this add-on advertises `en` (expand the advertised list
in `server.py` if you use another language — recognition is automatic).

## Setup

1. Install and start the add-on. Home Assistant finds it: accept the
   **Wyoming Protocol** integration it offers (Settings → Devices & services).
2. Settings → Voice assistants → your assistant → **Speech-to-text**: pick
   **parakeet**.

The model files (~640 MB) are baked into the image, so after installation the
add-on runs fully offline.

## Resource use — read this first

Parakeet is a 0.6B-parameter model. Expect **~1.5 GB RAM resident** while running
(measured on an i5-8250U) and a ~3 GB image. On a small host, stop another STT
add-on (e.g. Whisper) while this serves your pipelines, or expect swap pressure.
CPU use is bursty only while decoding (measured 52–136 ms per short command,
~200–600 ms for multi-second utterances including trailing pauses).

## Why Parakeet (measured on the Toki host, 2026-12-29/30)

Against TinyASR (this repo's tinyasr add-on) and Whisper Small on identical
VAD-trimmed audio from real satellites/TTS clips: Parakeet produced **zero empty
transcripts** (TinyASR blanked on 3 of 10 short clips) and matched or beat both
on accuracy, at a median decode time between the two. Short/quiet utterances are
where the smaller model goes blank; Parakeet's advantage is exactly there.

## Options

| option | default | |
|---|---|---|
| `threads` | 4 | sherpa-onnx inference threads. Lower = less CPU contention, slower decode. |
| `debug_logging` | false | Log each request's transcript. |

## Credits

Model: NVIDIA Parakeet TDT 0.6B v3, CC BY 4.0. ONNX int8 export by the
sherpa-onnx project (`csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8`).
Runtime: sherpa-onnx (Apache-2.0), wyoming (MIT).
