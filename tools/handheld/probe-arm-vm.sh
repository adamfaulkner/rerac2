#!/usr/bin/env bash
# Run the ReRAC2 GLES probe in the first port's generic Cortex-A53 VM.
set -euo pipefail
if [[ $# != 5 ]]; then
    echo "Usage: $0 VM_INPUTS MINIMAL_INITRD ARM_SYSROOT ARM_PROBE NEW_OUTPUT_DIRECTORY" >&2
    exit 2
fi

vm=$(realpath -e -- "$1")
minimal_initrd=$(realpath -e -- "$2")
sdk=$(realpath -e -- "$3")
probe=$(realpath -e -- "$4")
out=$(realpath -m -- "$5")
for path in "$vm" "$sdk" "$out"; do
    if [[ $path == *,* ]]; then
        echo "QEMU device paths cannot contain commas: $path" >&2
        exit 2
    fi
done
mkdir -- "$out"
mkdir -p -- "$out/init/bin" "$out/lab"
cp -- "$probe" "$out/lab/gles31-probe"
for applet in sh mkdir mount umount chroot insmod poweroff; do
    ln -s busybox "$out/init/bin/$applet"
done
cat >"$out/lab/mesa.json" <<'JSON'
{"file_format_version":"1.0.0","ICD":{"library_path":"/sdk/usr/lib/aarch64-linux-gnu/libEGL_mesa.so.0"}}
JSON

cat >"$out/init/init" <<'GUEST'
#!/bin/sh
set -e
export PATH=/bin:/sbin:/usr/bin:/usr/sbin
mkdir -p /proc /sys /dev /target
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t devtmpfs devtmpfs /dev
. /rerac-modules.sh
mount -t ext4 /dev/vda /target
mkdir -p /target/lab /target/sdk
mount -t 9p -o ro,trans=virtio,version=9p2000.L,msize=262144 lab /target/lab
mount -t 9p -o ro,trans=virtio,version=9p2000.L,msize=262144 sdk /target/sdk
mount --bind /dev /target/dev
mount -t proc proc /target/proc
mount -t sysfs sysfs /target/sys
mount -t tmpfs tmpfs /target/tmp
export EGL_PLATFORM=surfaceless LIBGL_ALWAYS_SOFTWARE=1 GALLIUM_DRIVER=llvmpipe
export MESA_GLES_VERSION_OVERRIDE=3.1 LP_NUM_THREADS=2 MESA_SHADER_CACHE_DISABLE=true
export __EGL_VENDOR_LIBRARY_FILENAMES=/lab/mesa.json LIBGL_DRIVERS_PATH=/sdk/usr/lib/aarch64-linux-gnu/dri
status=0
chroot /target /lib/ld-linux-aarch64.so.1 --library-path /lib:/sdk/usr/lib/aarch64-linux-gnu:/usr/lib /lab/gles31-probe || status=$?
echo "RERAC2_ARM_VM_PROBE_EXIT=$status"
umount /target/tmp /target/sys /target/proc /target/dev /target/sdk /target/lab
umount /target
echo RERAC2_ARM_VM_CLEAN_UNMOUNT
poweroff -f
GUEST
chmod +x "$out/init/init"
(cd "$out/init" && find . -print0 | cpio --quiet --null -o -H newc | gzip -n) >"$out/init.cpio.gz"
cat "$minimal_initrd" "$vm/vm-modules.cpio.gz" "$out/init.cpio.gz" >"$out/initrd.gz"

cmd=("${QEMU_SYSTEM_AARCH64:-qemu-system-aarch64}" -machine virt -cpu cortex-a53 -accel tcg
    -smp 4 -m 1024 -display none -monitor none -serial stdio -nic none -no-reboot
    -kernel "$vm/linux" -initrd "$out/initrd.gz" -append 'console=ttyAMA0 rdinit=/init panic=-1'
    -drive "if=none,id=root,format=raw,snapshot=on,file=$vm/muos-base.ext4" -device virtio-blk-pci,drive=root
    -virtfs "local,path=$out/lab,mount_tag=lab,security_model=none,readonly=on"
    -virtfs "local,path=$sdk,mount_tag=sdk,security_model=none,readonly=on")
printf '%q ' "${cmd[@]}" >"$out/command.txt"
sha256sum "$out/initrd.gz" "$out/lab/gles31-probe" >"$out/inputs.sha256"
TMPDIR="$out" timeout --kill-after=5s 90s "${cmd[@]}" >"$out/serial.log" 2>&1
python3 - "$out" <<'PY'
import json
import sys
from pathlib import Path

out = Path(sys.argv[1])
log = (out / "serial.log").read_text(errors="replace")
if not all(marker in log for marker in ("RERAC2_ARM_VM_PROBE_EXIT=0\n", "RERAC2_ARM_VM_CLEAN_UNMOUNT\n", "reboot: Power down")):
    raise SystemExit(f"ARM probe or shutdown did not finish cleanly. See {out / 'serial.log'}")
probe = next(json.loads(line) for line in log.splitlines() if line.startswith('{"schema":1,"kind":"native-gles-pbuffer-probe"'))
if not (probe["passed"] and "llvmpipe" in probe["renderer"] and probe["version"].startswith("OpenGL ES 3.1 ")
        and probe["vertex_data_textures"] and probe["pixel"] == [36, 64, 128, 255]):
    raise SystemExit(f"Unexpected GLES readback. See {out / 'serial.log'}")
(out / "probe.json").write_text(json.dumps(probe, indent=2) + "\n")
print(f"Cortex-A53: {probe['version']}, {probe['renderer']}, exact {probe['pixel']}; guest shut down")
PY
