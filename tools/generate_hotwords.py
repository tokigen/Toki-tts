#!/usr/bin/env python3
"""Generate a Toki hotword file for TinyASR context biasing from an entity inventory.

Reads the CSV produced for Toki (`entity_inventory.csv`: entity_id,name,domain,area,...,
assist_exposed,toki_commandable) and writes one prioritized phrase per line:

  1. area names (what Toki resolves "in the kitchen" against)
  2. --extra phrases (people's names, nicknames, Toki itself)
  3. device names of commandable / Assist-exposed entities
  4. remaining entity display names

The recognizer's context graph keeps at most the first 64 phrases, so order matters:
write the phrases your household actually says first. Duplicates (case-insensitive,
trailing state words stripped) are dropped. Pass `--max 0` for no cap (still capped).

Usage:
  generate_hotwords.py entity_inventory.csv [--extra "Jenn,Mike,Toki"] [--max 24] [-o hotwords.txt]

The default cap is deliberately small: measured on this project's fixtures, generated files of
16-64 phrases flipped one correct word while a single narrow phrase did not. Start small,
benchmark A/B on your own recordings (tools/benchmark.py), and raise --max only for phrases
that demonstrably help. --max 0 means the recognizer's hard limit of 64.
"""
import argparse
import csv
import re
import sys

STATE_WORDS = {"on", "off", "open", "closed", "unavailable", "unknown"}


def clean(name):
    name = (name or "").strip().replace("’", "'").replace("‘", "'")
    name = re.sub(r"\s+", " ", name)
    # Drop a trailing state word left over from "<device> <state>" style names.
    parts = name.split()
    while len(parts) > 1 and parts[-1].lower() in STATE_WORDS:
        parts.pop()
    return " ".join(parts)


def junk(phrase):
    """Serial-number names (\"Tstat-DF285F\", \"RollerBlind 0001\", \"Curtain 3 4ACF\") are
    never spoken aloud; as context phrases they only crowd the beam and can flip good
    hypotheses to bad ones. A token mixing letters+digits, or a bare number >= 3 digits,
    marks the phrase as junk."""
    for tok in re.split(r"[^A-Za-z0-9]+", phrase):
        if tok.isdigit() and len(tok) >= 3:
            return True
        if len(tok) >= 4 and any(c.isdigit() for c in tok) and any(c.isalpha() for c in tok):
            return True
    return False


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("inventory")
    ap.add_argument("--extra", default="", help="comma-separated phrases, after areas")
    ap.add_argument("--max", type=int, default=24, help="phrase cap (0 = 64, the recognizer limit); start small, benchmark, then grow")
    ap.add_argument("-o", "--out", default="-", help="output file (default stdout)")
    args = ap.parse_args()

    rows = list(csv.DictReader(open(args.inventory, newline="", encoding="utf-8")))
    if not rows or "name" not in rows[0]:
        raise SystemExit("inventory CSV has no 'name' column")

    def yes(row, *cols):
        return any(row.get(c, "").strip().lower() == "yes" for c in cols)

    phrases, seen = [], set()

    def add(phrase):
        phrase = clean(phrase)
        key = phrase.lower()
        if phrase and key not in seen and len(phrase.split()) <= 5 and not junk(phrase):
            seen.add(key)
            phrases.append(phrase)

    for row in rows:  # 1. areas
        add(row.get("area", ""))
    for phrase in args.extra.split(","):  # 2. household extras
        add(phrase)
    devs = []
    for row in rows:  # 3. commandable devices first
        if yes(row, "toki_commandable", "assist_exposed") and row.get("device"):
            devs.append(row["device"])
    devs.sort(key=lambda d: (len(d.split()), d.lower()))
    for d in devs:
        add(d)
    for row in rows:  # 4. display names, shortest first (most likely said aloud)
        if yes(row, "toki_commandable", "assist_exposed"):
            add(row["name"])
    for row in rows:  # 5. everything else
        add(row["name"])

    cap = args.max or 64
    dropped = max(0, len(phrases) - cap)
    phrases = phrases[:cap]
    out = "\n".join(phrases) + "\n"
    if args.out == "-":
        sys.stdout.write(out)
    else:
        open(args.out, "w", encoding="utf-8").write(out)
    print(f"# {len(phrases)} phrases ({dropped} dropped over the {cap} cap)", file=sys.stderr)


if __name__ == "__main__":
    main()
