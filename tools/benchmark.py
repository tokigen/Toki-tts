#!/usr/bin/env python3
"""Benchmark Wyoming STT servers (Toki TinyASR vs stock TinyASR vs Whisper) on real commands.

Manifest: JSON Lines, one case per line:
  {"wav": "cases/dim_living_room.wav", "language": "en",
   "expect": "dim the living room", "intent": "dim living room lights", "note": "TV on"}

`expect` is a case-insensitive substring that must appear in the transcript for a pass.
Paths are relative to the manifest's directory (or absolute).

Usage:
  benchmark.py MANIFEST --server LABEL=HOST:PORT [--server LABEL2=HOST:PORT ...] --out results.csv

Servers are compared on the same audio, back to back, so run each server under identical
conditions (same host load, one at a time). The number that matters for Toki is not raw
word error rate: it is the pass rate of `expect`, i.e. whether the deterministic parser
receives a phrase it can act on, plus latency after the last audio chunk.
"""
import argparse
import csv
import json
import statistics
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))
from wyoming_client import read_wav, transcribe  # noqa: E402


def pct(values, q):
    if not values:
        return 0.0
    s = sorted(values)
    return s[min(len(s) - 1, int(q * len(s)))]


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("manifest")
    ap.add_argument("--server", action="append", required=True, help="LABEL=HOST:PORT (repeatable)")
    ap.add_argument("--out", default="results.csv")
    ap.add_argument("--timeout", type=float, default=120.0)
    args = ap.parse_args()

    manifest = Path(args.manifest)
    base = manifest.parent
    cases = []
    for line in manifest.read_text().splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            cases.append(json.loads(line))
    if not cases:
        raise SystemExit("manifest has no cases")

    servers = []
    for spec in args.server:
        label, _, addr = spec.partition("=")
        host, _, port = addr.rpartition(":")
        servers.append((label, host, int(port)))

    # Load audio once; a bad WAV fails the run up front instead of mid-benchmark.
    audio = []
    for case in cases:
        path = Path(case["wav"])
        if not path.is_absolute():
            path = base / path
        audio.append(read_wav(str(path)))

    rows = []
    for label, host, port in servers:
        passed = 0
        after_all, total_all = [], []
        for case, pcm in zip(cases, audio):
            row = {"server": label, "wav": case["wav"], "intent": case.get("intent", ""),
                   "expect": case.get("expect", ""), "result": "", "text": "",
                   "ms_after_last_chunk": "", "ms_total": "", "error": ""}
            try:
                text, after, total = transcribe(host, port, pcm, case.get("language", "en"), args.timeout)
                ok = case.get("expect", "").lower() in text.lower()
                row.update(result="yes" if ok else "no", text=text,
                           ms_after_last_chunk=round(after * 1000), ms_total=round(total * 1000))
                passed += ok
                after_all.append(after * 1000)
                total_all.append(total * 1000)
            except Exception as e:  # keep going: one bad case must not lose the rest
                row.update(result="no", error=f"{type(e).__name__}: {e}")
            rows.append(row)
            print(f"[{label}] {'PASS' if row['result'] == 'yes' else 'FAIL'} "
                  f"{row['ms_after_last_chunk'] or '-'}ms {row['text'] or row['error']!r}  <- {case['wav']}")
        print(f"{label}: {passed}/{len(cases)} pass, "
              f"after-last-chunk median {statistics.median(after_all):.0f} ms p95 {pct(after_all, 0.95):.0f} ms, "
              f"total median {statistics.median(total_all):.0f} ms\n")

    with open(args.out, "w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    print(f"wrote {args.out}")


if __name__ == "__main__":
    main()
