#!/bin/sh
# Parakeet Wyoming STT: read options from Supervisor's options.json (no bashio/s6 needed).
set -e

options() {
    python3 -c "import json,sys; print(json.load(open('/data/options.json')).get('$1', '$2'))"
}

threads=$(options threads 4)
debug=$(options debug_logging False)
args="--uri tcp://0.0.0.0:10300 --model-dir /models --threads $threads"
if [ "$debug" = "True" ] || [ "$debug" = "true" ]; then
    args="$args --debug"
fi

exec python3 /server.py $args
