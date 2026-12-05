# Local Linux porting workspace

This uses the first ReRAC port's rootless Podman, private Weston and
frame-exact game capture workflow. The development container is dedicated to
ReRAC2. No host build packages are needed.

From the ReRAC2 checkout, build the image and start the container with your own
supported Going Commando ISO.

```sh
podman build -t localhost/rerac2-dev -f .devcontainer/Dockerfile .devcontainer
.devcontainer/start.sh /path/to/going-commando.iso
```

If you already have the first port's `localhost/rerac-dev:latest` image and its
idle `rerac-cargo` volume, set `RERAC2_DEV_IMAGE=localhost/rerac-dev:latest
RERAC2_CARGO_VOLUME=rerac-cargo` on the start command to reuse them. Avoid
concurrent builds through the shared volume. Use `podman start rerac2-dev` to
resume your existing container. `RERAC2_DEV_CONTAINER` changes its name when
creating another environment.

The ISO is mounted at `/disc.iso` read-only. The first command below extracts
and verifies the disc into ignored `extracted/`. Reuse that tree on later runs.
The project and Cargo target are independent of ReRAC's.

```sh
podman exec rerac2-dev cargo xtask regen-data
podman exec rerac2-dev cargo dev-build --locked
podman exec rerac2-dev cargo xtask test-quick
```

Capture an Aranos control on an isolated Wayland output. The capture helper
retains the complete game and Weston logs, checks the actual backend and
decoded PNG, and leaves the image for visual review. It disables sound,
settings and saves for automated runs.

```sh
podman exec -e RC_LEVEL=0 -e RC_SCENES=0 rerac2-dev \
  .devcontainer/capture.sh vulkan work/render-validation/aranos-vulkan
```

Pass `gl` for the GL API Mesa selects by default, or `gles31` for its ES 3.1
validation lane. This lane caps both Mesa GL and GLES and requires the game
adapter to report OpenGL ES 3.1. The caps apply only to the local validation
processes. The helper uses `target/debug/rerac2` unless `RERAC2_BIN` is set.
Use `RC_CAPTURE_WINDOW=1` to check presentation to the actual game window,
or leave it unset for the game's internal frame. For more capture and scripted
input options, see [engine switches](dev-switches.md).
