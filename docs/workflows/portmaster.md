# ReRAC2 PortMaster workflow

The player package targets AArch64 on muOS 2606.0 Andromeda and uses the
card PortMaster uses for Ports. See [the player guide](../../packaging/portmaster/player-install.md)
for installation and [the player build](#build-the-player-package) for the
source recipe. The port uses the same Westonpack, private seatd, X11/EGL
handoff and muOS controller mapping as the first ReRAC port. It draws into
a fixed 640×480 frame with the handheld graphics preset and audio enabled.

The device check, private packaging and SSH examples below document the
legacy development setup on muOS 2601.0 Jacaranda.

## Install the device check

`rerac2setup.zip` is the standalone ARM graphics check. Copy it to SD2's
`ports/autoinstall/`, install it with PortMaster, and open **ReRAC2 Setup**.
It reports the GPU, GLES version and exact integer-texture readback in
`rerac2setup/log.txt`. Gameplay uses the separate ARM engine package below.

To rebuild the device-check ZIP from the Cortex-A53 cross-builder, compile
the existing GLES probe and pass the executable to the packager.

```sh
mkdir -p work/handheld
handheld-linker -O2 tools/render/gles31-probe.c \
  -o work/handheld/gles31-probe.aarch64 -lEGL -lGLESv2
tools/package/portmaster.py --device-check work/handheld/gles31-probe.aarch64 \
  work/handheld/rg40xxh-setup
```

## Build the archive

Use the first ReRAC port's pinned `localhost/rerac-handheld:bringup-2601.0`
image. Set `bridge` to a frozen ReRAC bridge runtime `candidate/` from the
backup. It needs `build-info.json`, `seatd.aarch64`, the runtime helpers,
`runtime/compat/libcrusty-cleanup.so` and `runtime/compat/libfb-pan.so`. The
validated candidate in the reference checkout is
`work/handheld/20261205T204816Z-build-bridge-runtime-7ffe24a668b6/candidate/`.

From the ReRAC2 checkout:

```sh
mkdir -p work/handheld
podman run --rm --pull=never --userns keep-id --security-opt label=disable \
  -v "$PWD:/workspace/rerac2" -v "$bridge:/bridge:ro" \
  -v rerac-handheld-cargo:/home/dev/.cargo -w /workspace/rerac2 \
  localhost/rerac-handheld:bringup-2601.0 \
  env CARGO_TARGET_DIR=/workspace/rerac2/target/handheld \
  tools/handheld/build-portmaster.sh /bridge work/handheld/rg40xxh-port
```

The Cortex-A53 release uses ThinLTO and one codegen unit. The build freezes
the ARM engine, extractor and separate debug symbols in
`work/handheld/rg40xxh-port/arm/`. The install archive is
`work/handheld/rg40xxh-port/portmaster/rerac2.zip`. It contains the launch
script, runtime helpers, binaries, shaders and metadata. Supply the player's
verified disc extraction separately. [PortMaster packaging](https://portmaster.games/contribute/porting/packaging/)

To ship a shader seed, pass `--program-cache` with the folder of `.glbin`
files captured on the RG40XX H to `tools/package/portmaster.py` alongside
the frozen ARM candidate and bridge. The package stores them in one
archive. The launcher extracts them into its private RAM session and the
driver checks compatibility before using each entry.

Before installing, run `tools/handheld/check-arm.sh` on the `arm/` directory
with the pinned muOS rootfs and the verified NTSC-U v2.00 data. The command and
runtime inputs are in the [ARM validation workflow](h700-local.md#arm-candidate-and-qemu).

## Install the legacy developer package

Set the Ports install location to SD2 and install the ZIP from SD2's
`ports/autoinstall/` directory.
Use the Westonpack 0.2 runtime recorded for muOS 2601.0. Copy the extracted
Going Commando data folder contents into the installed `rerac2/data/` and
launch **ReRAC2** from **Ports**. Press **Menu + Start** to exit.
The package README also records the controls and session log locations.
Device runs verify the native Mali presentation and menu return.
[PortMaster installation](https://portmaster.games/installation/installing-ports/)

## Build the player package

Pass `--player-setup` before the bridge and output arguments to
`tools/handheld/build-portmaster.sh`. For packaging an existing frozen ARM
candidate, run `python3 -B tools/package/portmaster.py --player-setup ARM BRIDGE OUT`.
This opts into the [player install flow](../../packaging/portmaster/player-install.md).
Keep these candidate archives private until the build and license gates in
the [handheld release plan](../plan/handheld-release.md) pass.

A separate engine build recipe is available for Linux builders. It uses a
pinned Rust image and Debian's cross compiler and snapshot sysroot. It
produces the two ARM binaries and ELF reports with the existing Cortex-A53
and ThinLTO flags. It requires no disc or firmware image. The binaries
passed ABI and command-line checks under pinned muOS userspace in QEMU.
See the [handheld test results](../plan/handheld-release.md#6-handheld-qualification).

```sh
podman build --platform linux/amd64 -t localhost/rerac2-arm-builder \
  .devcontainer/handheld
podman run --rm --userns keep-id --security-opt label=disable \
  -v "$PWD:/workspace/rerac2" -w /workspace/rerac2 \
  localhost/rerac2-arm-builder \
  env CARGO_HOME=/workspace/rerac2/target/handheld-cargo \
      CARGO_TARGET_DIR=/workspace/rerac2/target/handheld-public \
  tools/handheld/build-arm.sh work/handheld/public-arm
```

### Build a tagged release

Check out the release tag in a clean clone. Keep `rerac2.zip` as the
PortMaster filename and use the tag to distinguish release revisions.
The repository contains the [exact bridge sources](../../vendor/rerac-handheld-bridge/)
and the reviewed [dependency notices](../../packaging/portmaster/release-notices/).

```sh
tag=handheld-v0.1.6-r2
git switch --detach "$tag"
mkdir -p work/handheld
curl --fail --location \
  https://codeload.github.com/kennylevinsen/seatd/tar.gz/3e9ef69f14f630a719dd464f3c90a7932f1c8296 \
  --output work/handheld/seatd.tar.gz
podman build --platform linux/amd64 -t localhost/rerac2-arm-builder .devcontainer/handheld
podman run --rm --userns keep-id --security-opt label=disable \
  -v "$PWD:/workspace/rerac2" localhost/rerac2-arm-builder \
  env CARGO_HOME=/workspace/rerac2/target/handheld-cargo \
      CARGO_TARGET_DIR=/workspace/rerac2/target/handheld-public CARGO_BUILD_JOBS=1 \
  tools/handheld/build-release.sh "$tag" work/handheld/seatd.tar.gz "work/handheld/$tag"
```

The release builder verifies the bridge source and seatd pins, checks the
tag and clean source tree, and matches the notice bundle to the lockfile
and Rust toolchain. The `portmaster/` output contains `rerac2.zip`,
`SHA256SUMS`, `ZIP-CONTENTS.json`, and the CycloneDX SBOM
`rerac2.cdx.json`. Keep symbols and logs in `arm/` for development.

For an independent rebuild, mount a fresh clone of the same tag at
`/workspace/rerac2` with a fresh Cargo target directory. Compare the
archive checksums, per-member receipts and SBOM. The
[Handheld build verification workflow](../../.github/workflows/handheld-check.yml)
can build and retain the package for a selected tag.

For a local player candidate, use `build-portmaster.sh --player-setup
--bridge-source RERAC_SOURCE SEATD_TARBALL OUT` or reuse a frozen bridge
candidate. `build-bridge.sh` also supports a bridge-only build.

For dependency review, run `cargo tree --locked --target
aarch64-unknown-linux-gnu -p rc-engine -p rc-extract --features
rc-engine/rg40xxh --edges normal,build --prefix none --format '{p}|{l}|{r}'`
in the builder. The first clean resolution listed 380 distinct product
and build components, including proc macros. Use the resolved tree and
compiled binaries to distinguish actual linked and embedded material
from build-only components. Bevy's default font embeds a subset of Fira
Mono. Its bytes matched the upstream Bevy revision pinned by the crate,
and the package includes the corresponding OFL notice.
[Bevy font notice](https://github.com/bevyengine/bevy/blob/b56fc29d3016e641754765244b5ba3f9cc504671/assets/fonts/FiraMono-LICENSE)

Run the source-only setup regression tests with
`python3 -B tools/package/test_disc_setup.py`.

## Publish an alpha and update the feed

The [ReRAC2 source file](../../rerac2.source.json) points to `ports.json` on
`handheld/portmaster`. The feed uses the release ZIP's embedded metadata and
the exact size and MD5 of its download. Keep `rerac2.zip` and the managed
paths `ReRAC2.sh` and `rerac2/` stable. The launcher keeps player state in
the adjacent `rerac2-user/` directory.

1. Commit the release on `handheld/portmaster` and choose the next unused
   package revision. The version in the tag must match `Cargo.toml`.

   ```sh
   tag=handheld-v0.1.6-r2
   fork=adamfaulkner/rerac2
   remote="https://github.com/$fork.git"
   git tag -a "$tag" -m "ReRAC2 ALPHA ${tag#handheld-}"
   git push "$remote" HEAD:refs/heads/handheld/portmaster "refs/tags/$tag"
   ```

2. Use that tag in [Build a tagged release](#build-a-tagged-release). Check
   `SHA256SUMS` in `work/handheld/$tag/portmaster/`. Before publishing when an
   Andromeda handheld is available, install this ZIP through PortMaster over
   the previous package, launch it and load an existing save. Keep the
   ZIP intact and keep `ports/rerac2-user/` in place.

3. Draft the GitHub prerelease, attach the matching files, then publish it.
   Use an `ALPHA` heading in the release notes and describe the known gameplay
   and progression issues. GitHub locks the assets once published.

   ```sh
   artifact="work/handheld/$tag/portmaster"
   (cd "$artifact" && sha256sum -c SHA256SUMS)
   gh release create "$tag" --repo "$fork" --verify-tag --draft --prerelease \
     --title "ReRAC2 ALPHA ${tag#handheld-} for PortMaster" \
     --notes-file work/handheld/release-notes.md \
     "$artifact/rerac2.zip" "$artifact/SHA256SUMS" \
     "$artifact/ZIP-CONTENTS.json" "$artifact/rerac2.cdx.json"
   gh release edit "$tag" --repo "$fork" --draft=false --prerelease --latest=false
   ```

4. Once the release download is publicly accessible, regenerate and commit
   the feed on the default branch. The generator checks the published SHA-256
   before inspecting the ZIP. `--check` verifies the checked-in catalog
   without changing files.

   ```sh
   git switch handheld/portmaster
   python3 tools/package/portmaster-catalog.py "$tag"
   python3 tools/package/portmaster-catalog.py --check "$tag"
   git add ports.json
   git commit -m "Offer $tag through the PortMaster feed"
   git push "$remote" HEAD:refs/heads/handheld/portmaster
   ```

To roll back the feed, repeat step 4 with the previous published tag.
Keep `rerac2.source.json` and its URL in place. PortMaster compares ZIP
hashes, so it also offers a reinstall when the feed points to a compatible
older build. Players apply the change themselves in **Manage Ports**.

## Update an installed port over SSH

Keep the install ZIP for first installs and changes to the bundled runtime or
PortMaster metadata. For engine and shader work, build only the game. Use the
same Cargo target directory each time to reuse the cross-build cache.
For a profile-guided engine build, set `RERAC2_ARM_PROFILE` inside the
container to the merged profile from the pinned toolchain. The build
records its SHA-256 in `build-options.txt`.

```sh
candidate="work/handheld/engine-$(date -u +%Y%m%dT%H%M%SZ)"
podman run --rm --pull=never --userns keep-id --security-opt label=disable \
  -v "$PWD:/workspace/rerac2" -v rerac-handheld-cargo:/home/dev/.cargo \
  -w /workspace/rerac2 localhost/rerac-handheld:bringup-2601.0 \
  env CARGO_TARGET_DIR=/workspace/rerac2/target/handheld-thin \
  tools/handheld/build-arm.sh --engine-only "$candidate"
```

Close ReRAC2 and use the console's SSH host or alias. The first command
shows which files would change and how many bytes would be written to SD2.
Add `--apply` to install them.

```sh
python3 -B tools/handheld/update-port.py muos "$candidate"
python3 -B tools/handheld/update-port.py muos "$candidate" --apply
```

When both machines have `zstd`, the updater looks for the installed engine's
checksum in the sibling ARM build directories and sends a binary delta if it
finds a match. Use `--base` to point to a build stored elsewhere. Use
`--ssh-command` to pass an existing SSH wrapper or options and `--launcher`
to include the two package-owned Python launcher scripts from this checkout.
Pass `--program-cache path/to/program-cache.zip` to install a verified
native shader seed in the same update.

To use the RAM-backed engine cache, pack the same frozen build with
`python3 -B tools/handheld/pack-engine-cache.py "$candidate" engine-cache.zip`
and pass `--launcher --engine-cache engine-cache.zip` to the updater. The
launcher copies the matching compressed image to RAM and mounts it read-only
for the session. The loose executable remains available for launch if the
cache is missing, stale, or unreadable. An engine or shader update without a
replacement cache removes the previous cache.

While the port runs, the launcher requests the stock 600 MHz GPU floor when
the device exposes that operating point. A watchdog restores the prior floor
when the launcher exits or the CPU or GPU reaches 80°C.

The updater keeps staging and rollback copies in RAM, verifies the replacement
files, and writes only changed files to SD2. A binary delta reduces network
traffic. The replacement executable is written once in full. Use the RAM-backed
benchmark override below for performance experiments that require zero SD2 writes.

## Time gameplay on the handheld

Pass `RERAC2_BENCH_CASE` into the normal muOS launcher handoff. The test
uses the installed engine and verified v2.00 extraction, keeps the normal
clock and 640×480 output, and exits on its own after a timed interval.
Steady gameplay routes allow five seconds of warmup. Use the same engine and
graphics settings for each comparison.

| Case | Input during the benchmark |
| --- | --- |
| `aranos` | Post-opening camera sweep of the ship interior |
| `oozla` | Forward walk and jump near the landing, followed by a foliage and fog camera sweep |
| `maktar` | Camera sweep around the resort's starting area |
| `endako` | Camera sweep of the city from the landing |
| `thugs` | First Thugs-for-Less movie, triggered from its Aranos corridor |
| `aranos-oozla` | Walk into the Aranos exit, fly to Oozla, and resume player control |
| `wupash` | Steer and fire in the Wupash Nebula space fight |
| `snivelak` | Camera sweep from the platform by Snivelak’s landing |
| `yeedil` | Alternating camera sweeps from Yeedil’s dock |

Start with `RERAC2_BENCH_SECONDS=30 RERAC2_BENCH_AUDIO=1`. Repeat a
promising build for 90 seconds on every route. Capture the launcher's
stdout on the host for each run. The benchmark launcher keeps its private
session files and logs in a RAM-backed `/dev/rerac2-bench-*` directory and
removes the session on exit.
The installed game data is mounted read-only and memory card and settings
writes are disabled. Check that muOS returns and that the display shows
the intended route. The EGL count measures render-thread swaps.

For a diagnostic run, set `RERAC2_BENCH_TRACE=1` to capture render-pass and
slow-frame logs. Use regular runs for FPS comparisons. To test another build
without updating SD2, set `RERAC2_BENCH_TREE` to a private
`/tmp/rerac2-candidate-*` directory containing its executable and shaders.
The worker mounts that directory read-only over the installed engine for the
duration of the test.

```sh
python3 packaging/portmaster/benchmark.py oozla 45 work/handheld/oozla.log
```

The FPS target is an average of 30 or more over each route's full timed
interval after warmup. The summary reports the lowest five-second window
along with p5 and p25 FPS, calculated from the inverse of the p95 and p75
inter-present times as in the first port. A qualifying run also records
fixed and gameplay rates within 57–63 Hz, the requested scripted input
and camera motion. The Oozla route also needs measured player displacement. Wupash verifies
that its spaceflight controller moves the ship throughout the timed interval.

Use at least 30 seconds and audio on for `thugs` and `aranos-oozla`. Both
begin timing as soon as the game and an EGL window are ready. The Thugs
summary checks the movie ID and reports the cadence of new pictures at
successful EGL swaps, the playback clock, the amount of PCM submitted and
audio-ring underruns. Aranos to Oozla verifies the requested destination and
return to gameplay. Its report separates background load, overlay swap and
arrival timing and shows maximum inter-present gaps. Use its phase metrics to
compare transitions because the capture contains gameplay, travel, and loading.
