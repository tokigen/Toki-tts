#!/usr/bin/env python3
"""Wyoming STT server for NVIDIA Parakeet TDT 0.6B v3 via sherpa-onnx (int8).

Whole utterance in, transcript out (requires_external_vad=True): HA's pipeline
endpointing decides when speech ends, this server transcribes the buffered audio
on audio-stop. The model auto-detects among its 25 languages; advertised as `en`
(the languages list is descriptive for HA's picker, detection is the model's).
"""
import argparse
import asyncio
import sys
import threading
import time
from pathlib import Path

import numpy as np
import sherpa_onnx
from wyoming.asr import Transcript, Transcribe
from wyoming.audio import AudioChunk, AudioStart, AudioStop
from wyoming.event import Event
from wyoming.info import Attribution, Describe
from wyoming.server import AsyncEventHandler, AsyncServer

ATTR = Attribution(
    name="parakeet",
    url="https://huggingface.co/nvidia/parakeet-tdt-0.6b-v3",
)
MODEL_NAME = "parakeet-tdt-0.6b-v3"
MODEL_VERSION = "0.6b-v3-int8"

_lock = threading.Lock()
_recognizer: sherpa_onnx.OfflineRecognizer | None = None
_debug = False


def log(msg: str) -> None:
    print(f"parakeet: {msg}", flush=True)


def load_models(model_dir: Path, threads: int) -> None:
    global _recognizer
    # model_type="tdt" is required for this export: without it sherpa-onnx
    # aborts on a missing vocab_size metadata field (it then auto-detects
    # the type from the model files, which is fine).
    _recognizer = sherpa_onnx.OfflineRecognizer.from_transducer(
        encoder=str(model_dir / "encoder.int8.onnx"),
        decoder=str(model_dir / "decoder.int8.onnx"),
        joiner=str(model_dir / "joiner.int8.onnx"),
        tokens=str(model_dir / "tokens.txt"),
        num_threads=threads,
        model_type="tdt",
        decoding_method="greedy_search",
    )


def transcribe(pcm: bytes) -> str:
    audio = np.frombuffer(pcm, dtype=np.int16).astype(np.float32) / 32768.0
    with _lock:
        stream = _recognizer.create_stream()
        stream.accept_waveform(16000, audio)
        _recognizer.decode_stream(stream)
        return stream.result.text.strip()


class Handler(AsyncEventHandler):
    def __init__(self, *args, **kwargs):
        super().__init__(*args, **kwargs)
        self.audio = bytearray()
        self.lang = "en"
        self.t0 = 0.0

    async def handle_event(self, event: Event) -> bool:
        if Describe.is_type(event.type):
            # Raw event: wyoming 1.8's AsrProgram dataclass has no
            # requires_external_vad field, but HA reads it from the JSON.
            attribution = {"name": ATTR.name, "url": ATTR.url}
            info = Event(
                type="info",
                data={
                    "asr": [
                        {
                            "name": "parakeet",
                            "description": "NVIDIA Parakeet TDT 0.6B v3 int8 (sherpa-onnx)",
                            "attribution": attribution,
                            "installed": True,
                            "version": MODEL_VERSION,
                            "models": [
                                {
                                    "name": MODEL_NAME,
                                    "description": "NVIDIA Parakeet TDT 0.6B v3 int8",
                                    "attribution": attribution,
                                    "installed": True,
                                    "version": MODEL_VERSION,
                                    "languages": ["en"],
                                }
                            ],
                            "supports_transcript_streaming": False,
                            "requires_external_vad": True,
                        }
                    ]
                },
            )
            await self.write_event(info)
            return True

        if Transcribe.is_type(event.type):
            transcribe_event = Transcribe.from_event(event)
            if transcribe_event.language:
                self.lang = transcribe_event.language
            return True

        if AudioStart.is_type(event.type):
            start = AudioStart.from_event(event)
            if (start.rate, start.width, start.channels) != (16000, 2, 1):
                await self.write_event(
                    Event(
                        type="error",
                        data={
                            "text": "audio must be 16000 Hz, 16 bit, mono",
                            "code": "unsupported-format",
                        },
                    )
                )
                return False
            self.audio = bytearray()
            self.t0 = time.time()
            return True

        if AudioChunk.is_type(event.type):
            self.audio.extend(AudioChunk.from_event(event).audio)
            return True

        if AudioStop.is_type(event.type):
            started = self.t0
            try:
                text = await asyncio.to_thread(transcribe, bytes(self.audio))
            except Exception as exc:  # keep the connection usable on decode failure
                log(f"decode failed: {exc!r}")
                await self.write_event(
                    Event(type="error", data={"text": "decode failed", "code": "internal-error"})
                )
                return True
            log(
                f"request: {self.lang}, {len(self.audio) / 32000:.2f} s of audio, "
                f"{(time.time() - started) * 1000:.0f} ms total"
                + (f": {text!r}" if _debug else "")
            )
            await self.write_event(Transcript(text=text, language=self.lang).event())
            return True

        return True


async def main() -> None:
    parser = argparse.ArgumentParser(description="Wyoming Parakeet STT server")
    parser.add_argument("--uri", default="tcp://0.0.0.0:10300")
    parser.add_argument("--model-dir", default="/models")
    parser.add_argument("--threads", type=int, default=4)
    parser.add_argument("--debug", action="store_true")
    args = parser.parse_args()

    global _debug
    _debug = args.debug

    t0 = time.time()
    load_models(Path(args.model_dir), args.threads)
    server = AsyncServer.from_uri(args.uri)
    log(
        f"listening on {args.uri}: model {MODEL_NAME} (int8), "
        f"loaded in {time.time() - t0:.1f}s, {args.threads} threads"
    )
    await server.run(lambda reader, writer: Handler(reader, writer))


if __name__ == "__main__":
    asyncio.run(main())
