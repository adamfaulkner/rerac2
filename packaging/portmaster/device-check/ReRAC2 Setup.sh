#!/bin/sh
set -e

port=$(CDPATH='' cd -- "$(dirname -- "$0")/rerac2setup" && pwd -P)
case "$port" in /mnt/sdcard/*) ;; *) echo 'Install ReRAC2 Setup on SD2.' >&2; exit 1 ;; esac
if ! awk '$2 == "/mnt/sdcard" && $4 ~ /(^|,)rw(,|$)/ { found = 1 } END { exit !found }' /proc/mounts; then
    echo 'SD2 is not mounted read/write.' >&2
    exit 1
fi

. /opt/muos/script/var/func.sh
SETUP_SDL_ENVIRONMENT() { :; }
return_action=$(cat /tmp/act_go 2>/dev/null || true)
case "$return_action" in
    launcher|explore|collection|history|appmenu) ;;
    app) return_action=appmenu ;;
    *) return_action=explore ;;
esac
trap 'printf "%s\n" "$return_action" >/tmp/act_go' EXIT
SETUP_APP rerac2-setup ""
printf '%s\n' "$return_action" >/tmp/act_go
trap - EXIT
unset LD_PRELOAD LD_LIBRARY_PATH PYTHONHOME PYTHONPATH
exec /usr/bin/python3 -B "$port/device-check.py"
