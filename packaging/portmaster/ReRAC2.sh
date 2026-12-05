#!/bin/sh
# muOS Ports uses the content launcher. Preserve its return route through SETUP_APP.
set -e
port=$(CDPATH='' cd -- "$(dirname -- "$0")/rerac2" && pwd -P)
case "$port" in /mnt/sdcard/*) ;; *) echo 'ReRAC2 must be installed on SD2.' >&2; exit 1 ;; esac
if ! awk '$2 == "/mnt/sdcard" && $4 ~ /(^|,)rw(,|$)/ { found = 1 } END { exit !found }' /proc/mounts; then
    echo 'SD2 is not mounted read/write.' >&2
    exit 1
fi

cd "$port"
. /opt/muos/script/var/func.sh
# The private bridge supplies the device's controller mapping and EGL/SDL paths.
SETUP_SDL_ENVIRONMENT() { :; }
return_action=$(cat /tmp/act_go 2>/dev/null || true)
case "$return_action" in
    launcher|explore|collection|history|appmenu) ;;
    app) return_action=appmenu ;;
    *) return_action=explore ;;
esac
trap 'printf "%s\n" "$return_action" >/tmp/act_go' EXIT
SETUP_APP rerac2-port ""
printf '%s\n' "$return_action" >/tmp/act_go
trap - EXIT
unset LD_PRELOAD LD_LIBRARY_PATH PYTHONHOME PYTHONPATH
exec /usr/bin/python3 -B "$port/runtime/run-port.py"
