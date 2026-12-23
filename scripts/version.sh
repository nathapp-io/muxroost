#!/bin/sh
set -eu
metadata=$(cargo metadata --format-version 1 --locked --no-deps)
printf '%s' "$metadata" | python3 -c '
import json, sys
packages = json.load(sys.stdin)["packages"]
print(next(p["version"] for p in packages if p["name"] == "muxroost"))
'
