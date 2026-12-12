#!/bin/sh
# muOS Ports uses the content launcher. Preserve its return route through SETUP_APP.
set -e
show_failure() {
    printf '%s\n' "$1" >&2
    if [ -x /opt/muos/frontend/muxmessage ]; then
        /opt/muos/frontend/muxmessage 0 "$1" -d 5 || true
    fi
    exit 1
}

port=$(CDPATH='' cd -- /mnt/sdcard/ports/rerac2 && pwd -P) || show_failure 'Install ReRAC2 on SD2 in PortMaster.'
case "$port" in /mnt/sdcard/*) ;; *) show_failure 'Install ReRAC2 on SD2 in PortMaster.' ;; esac
if ! awk '$2 == "/mnt/sdcard" && $4 ~ /(^|,)rw(,|$)/ { found = 1 } END { exit !found }' /proc/mounts; then
    show_failure 'SD2 is read-only or missing. Check the card and launch ReRAC2 again.'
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
