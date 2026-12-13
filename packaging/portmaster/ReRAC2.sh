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

launcher=$(realpath "$0") || show_failure 'Install ReRAC2 in PortMaster.'
case "$launcher" in
    /mnt/mmc/*) card=/mnt/mmc ;;
    /mnt/sdcard/*) card=/mnt/sdcard ;;
    *)
        # The combined Ports view can pass a launcher path under /mnt/union.
        card=/mnt/mmc
        if [ -d /mnt/sdcard/ports/rerac2 ] && {
            [ ! -d /mnt/mmc/ports/rerac2 ] ||
            [ ! -f /mnt/mmc/MUOS/PortMaster/config/muos_mmc_master_race.txt ]
        }; then
            card=/mnt/sdcard
        fi
        ;;
esac
if ! awk -v card="$card" '$2 == card && $4 ~ /(^|,)rw(,|$)/ { found = 1 } END { exit !found }' /proc/mounts; then
    show_failure 'The Ports card is read-only or missing. Check the card and launch ReRAC2 again.'
fi
port=$(realpath "$card/ports/rerac2") || show_failure 'Install ReRAC2 in PortMaster.'
[ "$port" = "$card/ports/rerac2" ] && [ -d "$port" ] || show_failure 'Install ReRAC2 in PortMaster.'

cd "$port"
. /opt/muos/script/var/func.sh
# The private bridge supplies the device's controller mapping and EGL/SDL paths.
SETUP_SDL_ENVIRONMENT() { :; }
action_file=${ACT_GO:-/tmp/act_go}
return_action=$(cat "$action_file" 2>/dev/null || true)
case "$return_action" in
    launcher|explore|collection|history|appmenu) ;;
    app) return_action=appmenu ;;
    *) return_action=explore ;;
esac
trap 'printf "%s\n" "$return_action" >"$action_file"' EXIT
SETUP_APP rerac2-port ""
printf '%s\n' "$return_action" >"$action_file"
trap - EXIT
unset LD_PRELOAD LD_LIBRARY_PATH PYTHONHOME PYTHONPATH
exec /usr/bin/python3 -B "$port/runtime/run-port.py"
