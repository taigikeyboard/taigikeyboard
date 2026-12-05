#!/usr/bin/env bash
# Discord webhook posting, shared by the release scripts and workflows.
# Sourced; needs only `python3` and `curl`.

# Posts <content> to <webhook>: no mentions, no link preview cards
# (SUPPRESS_EMBEDS, maintainer preference). Returns curl's status; each caller
# decides what an unset webhook or a refused post means.
discord_post() {
    local webhook="$1" content="$2"
    python3 -c 'import json, sys; print(json.dumps({"content": sys.argv[1], "allowed_mentions": {"parse": []}, "flags": 4}))' "$content" |
        curl -q -sSf --retry 3 -H 'Content-Type: application/json' --data-binary @- "$webhook" > /dev/null
}
