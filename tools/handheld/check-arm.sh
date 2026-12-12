#!/usr/bin/env bash
# Audit a candidate against muOS and run its headless launcher contracts on Cortex-A53.
set -euo pipefail
if [[ $# != 5 ]]; then
    echo "Usage: $0 CANDIDATE RUNTIME_ROOTFS RUNTIME_INDEX RERAC_CHECKOUT DATA_DIRECTORY" >&2
    exit 2
fi

candidate=$(realpath -e -- "$1")
runtime=$(realpath -e -- "$2")
index=$(realpath -e -- "$3")
audit_tools=$(realpath -e -- "$4/tools/handheld/src")
data=$(realpath -e -- "$5")
reports=$(mktemp -d -- "$candidate/abi.XXXXXXXX")
echo "ARM receipts in $reports"
if ! command -v aarch64-linux-gnu-readelf >/dev/null; then
    # GNU readelf reads AArch64 ELF files without a cross binutils installation.
    readelf=$(command -v readelf) || { echo "Install GNU readelf to audit the ARM candidate." >&2; exit 1; }
    mkdir "$reports/bin"
    ln -s "$readelf" "$reports/bin/aarch64-linux-gnu-readelf"
    export PATH="$reports/bin:$PATH"
fi

(cd "$candidate" && sha256sum -c SHA256SUMS) >"$reports/sha256.log"
PYTHONPATH="$audit_tools" PYTHONDONTWRITEBYTECODE=1 python3 - "$candidate" "$runtime" "$index" "$reports" <<'PY'
import json
import sys
from pathlib import Path

from elf import audit

candidate, runtime, index, reports = map(Path, sys.argv[1:])
inventory = json.loads(index.read_text())
if inventory.get("kind") != "runtime-rootfs":
    raise SystemExit("Expected a muOS runtime-rootfs index")
for program in ("rerac2", "rerac2-extract"):
    report = reports / program
    errors = audit(candidate / program, inventory, report, root=runtime)
    for entry in json.loads((report / "closure.json").read_text())["files"]:
        path = Path(entry["path"])
        if path.is_relative_to(runtime):
            pinned = inventory["entries"].get(path.relative_to(runtime).as_posix(), {})
            if pinned.get("sha256") != entry["sha256"]:
                errors.append(f"Target library differs from the runtime index: {path}")
    if errors:
        raise SystemExit("\n".join(errors))
PY

qemu=${QEMU_AARCH64:-qemu-aarch64}
if [[ -z ${QEMU_AARCH64:-} ]] && ! command -v "$qemu" >/dev/null; then
    qemu=qemu-aarch64-static
fi
guest=("$qemu" -cpu cortex-a53 -L "$runtime" -E LD_BIND_NOW=1
    "$runtime/lib/ld-linux-aarch64.so.1" --inhibit-cache
    --library-path "$runtime/lib:$runtime/usr/lib:$runtime/lib/aarch64-linux-gnu:$runtime/usr/lib/aarch64-linux-gnu")
timeout 30s "${guest[@]}" "$candidate/rerac2" --version-json >"$reports/version.json"
python3 -c 'import json, sys; d = json.load(sys.stdin); assert d["game"] == "rac2" and d["data_format"] == 1' <"$reports/version.json"

status=0
timeout 30s "${guest[@]}" "$candidate/rerac2" --data-dir "$reports/missing" >"$reports/missing.log" 2>&1 || status=$?
if [[ $status != 3 ]]; then
    echo "Expected exit 3 for missing game data, got $status. See $reports/missing.log" >&2
    exit 1
fi
timeout 600s "${guest[@]}" "$candidate/rerac2-extract" verify --out "$data" --json >"$reports/data.jsonl" 2>"$reports/data.log"
