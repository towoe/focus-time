#!/bin/sh
# Prints focus-time's status as one line of JSON for a Waybar `custom` module, read
# from the session's D-Bus `GetStatus`. Empty text without a session hides the module.

# `ttb <remaining> <duration> <paused>`; fails without a session.
reply=$(busctl --user call org.towoe.FocusTime /org/towoe/FocusTime \
    org.towoe.FocusTime GetStatus 2>/dev/null) || {
    echo '{"text":""}'
    exit 0
}
set -- $reply
remaining=$2 duration=$3 paused=$4

clock() {
    if [ "$1" -ge 3600 ]; then
        printf '%d:%02d:%02d' $(($1 / 3600)) $(($1 / 60 % 60)) $(($1 % 60))
    else
        printf '%02d:%02d' $(($1 / 60)) $(($1 % 60))
    fi
}

state=running
[ "$paused" = true ] && state=paused
# Whole percent of the session that has passed, for `format-icons` lists.
percentage=$(((duration - remaining) * 100 / (duration > 0 ? duration : 1)))

printf '{"text":"%s","alt":"%s","class":"%s","percentage":%d,"tooltip":"Focus: %s of %s, %s"}\n' \
    "$(clock "$remaining")" "$state" "$state" "$percentage" \
    "$(clock "$remaining")" "$(clock "$duration")" "$state"
