#!/usr/bin/env python3
"""Minimal Wyoming STT client (stdlib only): transcribe one WAV file against a server.

Usage: wyoming_client.py HOST PORT FILE.wav LANGUAGE
Prints the transcript, or exits non-zero on a protocol/timeout error.
The WAV must be 16 kHz, mono, 16-bit PCM.
"""
import json
import socket
import sys
import wave


def send_event(sock, kind, data=None, payload=b""):
    header = {"type": kind, "version": "1.7.2"}
    body = json.dumps(data or {}).encode()
    if body:
        header["data_length"] = len(body)
    if payload:
        header["payload_length"] = len(payload)
    sock.sendall(json.dumps(header).encode() + b"\n" + body + payload)


def read_event(f):
    line = f.readline()
    if not line:
        return None
    header = json.loads(line)
    data = {}
    if header.get("data_length"):
        data = json.loads(f.read(header["data_length"]))
    payload = f.read(header["payload_length"]) if header.get("payload_length") else b""
    return {"type": header.get("type"), "data": data, "payload": payload}


def read_wav(path):
    with wave.open(path) as w:
        params = (w.getframerate(), w.getnchannels(), w.getsampwidth())
        if params != (16000, 1, 2):
            raise SystemExit(f"{path}: need 16 kHz mono 16-bit, got rate={params[0]} channels={params[1]} width={params[2]}")
        return w.readframes(w.getnframes())


def transcribe(host, port, pcm, language, timeout=120.0):
    """Send one request; return (transcript, seconds_after_last_chunk, total_seconds)."""
    import time

    t0 = time.monotonic()
    sock = socket.create_connection((host, port), timeout=timeout)
    sock.settimeout(timeout)
    f = sock.makefile("rb")
    try:
        send_event(sock, "transcribe", {"language": language})
        send_event(sock, "audio-start", {"rate": 16000, "width": 2, "channels": 1})
        for i in range(0, len(pcm), 3200):
            send_event(
                sock,
                "audio-chunk",
                {"rate": 16000, "width": 2, "channels": 1},
                pcm[i : i + 3200],
            )
        sent_at = time.monotonic()
        send_event(sock, "audio-stop", {})
        while True:
            event = read_event(f)
            if event is None:
                raise TimeoutError("server closed the connection without a transcript")
            if event["type"] == "transcript":
                now = time.monotonic()
                return event["data"].get("text", ""), now - sent_at, now - t0
            if event["type"] == "error":
                raise RuntimeError(f"server error: {event['data']}")
    finally:
        sock.close()


def main():
    if len(sys.argv) != 5:
        raise SystemExit("usage: wyoming_client.py HOST PORT FILE.wav LANGUAGE")
    host, port, path, language = sys.argv[1], int(sys.argv[2]), sys.argv[3], sys.argv[4]
    text, after, total = transcribe(host, port, read_wav(path), language)
    print(text)
    print(f"# {after * 1000:.0f} ms after last chunk, {total * 1000:.0f} ms total", file=sys.stderr)


if __name__ == "__main__":
    main()
