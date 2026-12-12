#!/bin/sh
set -eu

sysroot=/opt/handheld/sysroot
case "${0##*/}" in
    handheld-pkg-config)
        export PKG_CONFIG_SYSROOT_DIR="$sysroot"
        export PKG_CONFIG_LIBDIR="$sysroot/usr/lib/aarch64-linux-gnu/pkgconfig:$sysroot/usr/share/pkgconfig"
        unset PKG_CONFIG_PATH
        exec pkg-config "$@"
        ;;
    handheld-linker) compiler=aarch64-linux-gnu-gcc ;;
    handheld-cxx) compiler=aarch64-linux-gnu-g++ ;;
    *) exit 2 ;;
esac
exec "$compiler" --sysroot="$sysroot" -mcpu=cortex-a53 \
    "-Wl,-rpath-link,$sysroot/lib/aarch64-linux-gnu" \
    "-Wl,-rpath-link,$sysroot/usr/lib/aarch64-linux-gnu" "$@"
