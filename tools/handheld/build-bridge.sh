#!/usr/bin/env bash
# Recreate the minimal ReRAC bridge from pinned source inputs in the ARM builder.
set -euo pipefail
if [[ $# != 3 ]]; then
    echo "Usage: $0 FROZEN_RERAC_SOURCE_DIR SEATD_SOURCE_TARBALL NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

tools=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)
source_root=$(realpath -e -- "$1")
seatd_archive=$(realpath -e -- "$2")
output=$(realpath -m -- "$3")
seatd_commit=3e9ef69f14f630a719dd464f3c90a7932f1c8296
seatd_sha256=5c77f8b7c4cea65197ea734217ebd3d7304ff550a6e8eb837c0417bcf892e17a
(cd "$source_root" && sha256sum -c "$tools/bridge-sources.sha256")
printf '%s  %s\n' "$seatd_sha256" "$seatd_archive" | sha256sum -c -

work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
tar -xf "$seatd_archive" --strip-components=1 -C "$work"
mkdir -- "$output"
mkdir -- "$output/licenses" "$output/runtime" "$output/runtime/compat"
cp -- "$source_root/LICENSE" "$output/licenses/rerac-ISC.txt"
cp -- "$work/LICENSE" "$output/licenses/seatd-MIT.txt"
bridge="$source_root/crates/rc-engine/handheld"
for module in client foreground namespaces squashfs weston framebuffer; do
    cp -- "$bridge/$module.py" "$output/runtime/"
done

compiler=(handheld-linker -std=c11 -O2 -Wall -Wextra -Werror)
"${compiler[@]}" -fPIC -shared -pthread "$bridge/crusty_cleanup.c" -o "$output/runtime/compat/libcrusty-cleanup.so"
"${compiler[@]}" -fPIC -shared -pthread "$bridge/fb_pan.c" -o "$output/runtime/compat/libfb-pan.so"
(
    cd "$work"
    "${compiler[@]}" -D_XOPEN_SOURCE=700 -D__BSD_VISIBLE -D_NETBSD_SOURCE \
        '-DSEATD_VERSION="0.8.0"' '-DSEATD_DEFAULTPATH="/run/seatd.sock"' '-DREL_SRC_DIR=""' -I include -I . \
        common/{log,linked_list,terminal,connection,evdev,drm,wscons}.c \
        seatd/{poller,seat,client,server,seatd}.c -o "$output/seatd.aarch64" -lrt
)
python3 - "$output" "$tools/bridge-sources.sha256" "$seatd_commit" "$seatd_sha256" <<'PY'
import hashlib
import json
from pathlib import Path
import sys

output, inventory = map(Path, sys.argv[1:3])
files = {}
for path in sorted(output.rglob('*')):
    if path.is_file():
        files[path.relative_to(output).as_posix()] = {
            'sha256': hashlib.sha256(path.read_bytes()).hexdigest(),
        }

(output / 'build-info.json').write_text(json.dumps({
    'kind': 'rerac2-bridge-candidate',
    'target': 'aarch64-unknown-linux-gnu',
    'cpu': 'cortex-a53',
    'bridge_source_inventory_sha256': hashlib.sha256(inventory.read_bytes()).hexdigest(),
    'seatd_source_commit': sys.argv[3],
    'seatd_source_archive_sha256': sys.argv[4],
    'files': files,
}, indent=2) + '\n')
PY
