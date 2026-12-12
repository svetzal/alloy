#!/bin/sh
printf '{"applicable": true, "followed": true, "signals": %s}' "$(cat "$4")"
