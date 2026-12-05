#!/usr/bin/env bash
# Create a local development container from the checkout root.
set -euo pipefail

if [[ $# != 1 || ! -f "$1" ]]; then
    echo "Usage: .devcontainer/start.sh /path/to/going-commando.iso" >&2
    exit 2
fi

root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
iso=$(realpath -- "$1")
container=${RERAC2_DEV_CONTAINER:-rerac2-dev}
image=${RERAC2_DEV_IMAGE:-localhost/rerac2-dev:latest}
cargo_volume=${RERAC2_CARGO_VOLUME:-rerac2-cargo}

podman run -d --name "$container" --pull=never \
    --userns keep-id --user "$(id -u):$(id -g)" --group-add keep-groups \
    --device /dev/dri --security-opt label=disable \
    -v "$root:/workspace/rerac2" -v "$cargo_volume:/home/dev/.cargo" -v "$iso:/disc.iso:ro" \
    -w /workspace/rerac2 -e RC_ISO=/disc.iso \
    -e RC_SETTINGS_FILE=0 -e RC_SAVE_DIR=0 -e RC_CACHE=0 \
    "$image" sleep infinity
