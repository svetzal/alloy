#!/bin/sh
cat <<'VERDICT'
{
  "applicable": true,
  "followed": false,
  "signals": { "print_macros": [{ "macro": "println", "where": "src/main.rs:3" }] },
  "evidence": ["1 print macro is used"],
  "locations": [{ "path": "src/main.rs", "line": 3 }]
}
VERDICT
