#!/bin/bash
# Filas finales, en uso normal: run.mjs anota la carga antes y después de cada corrida.
cd "$(dirname "$0")"; T=$1
go() { LIMIT=700 node run.mjs "$1" "$T" "test=export&latency=quality&set=$2&name=f-$2-$3" >/dev/null; pgrep -x "rustc|cargo|clang" >/dev/null && echo "OJO: compilación durante $1 $2 $3"; sleep 5; }
for i in 1 2 3; do [ -s "$T/webkit-f-4k-$i.json" ] || go webkit 4k $i; done
go webkit 1080 1; go chrome 4k 1
