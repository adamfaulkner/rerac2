# Local Linux porting workspace

This uses the first ReRAC port's rootless Podman, private Weston and
frame-exact game capture workflow. The development container is dedicated to
ReRAC2. No host build packages are needed.

The [H700 bring-up plan](../plan/h700-bring-up.md) covers the ARM release
build, physical validation and performance work.

From the ReRAC2 checkout, build the image and start the container with your
NTSC-U v2.00 Going Commando ISO. [Development reference](game-data.md#development-reference)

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

## GL renderer

Use `WGPU_BACKEND=gl` for native GL presentation. The renderer passes the
window system display connection to wgpu and requests an ES 3.1 context when
EGL selects the ES API. EGL may select desktop OpenGL on a system that offers
both APIs. The reported adapter version is the authority for each run.
The `gles31` capture lane forces and verifies ES 3.1 on the local Mesa setup.

The game's linear screen-space color and fog interpolation is reconstructed on
GL from clip W. The game uses its own light and shadow passes. Its GL view
bindings supply real view uniforms and small placeholders for unused Bevy PBR
resources. The [dependency patches](../../vendor/README.md) preserve per-sample
shadow resolve. On GLES 3.1 this requires `GL_OES_sample_variables`.
When GL lacks fragment sample-index shading, the game offers the single-sample
Original and Off anti-aliasing modes.

The H700 Mali-G31 limits recorded by the first ReRAC port include zero
vertex-stage shader storage buffers. On GL, adapters exposing fewer than eight
storage buffers per stage use the same game bytes through `RGBA32Uint`
textures. Bevy uses its uniform mesh data and CPU preparation in that mode.
Set `RC_GL_VERTEX_DATA_TEXTURES=1` to test that path on a local GPU with
higher limits. The game logs the requested storage limit and which data path
it selected. Vulkan uses its ordinary storage-buffer path.

Use the [GLES capability probe](../../tools/render/README.md) for a
GLSL ES 3.10 resource and readback check independent of the game.

## Matched renderer checks

Use a separate output directory for every run. To exercise the Oozla gameplay
route, pass these arguments to the same capture helper on each backend.

```sh
podman exec -e RC_LEVEL=1 -e RC_SCENES=0   -e 'RC_PLAY_SCRIPT=45-100:stick 0 -1,70:press X' -e RC_PLAY_TRACE=1   rerac2-dev .devcontainer/capture.sh gles31 work/render-validation/oozla-es31
```

For the Aranos ship screen, run level 0 with scenes on and
`RC_SCREENSHOT_FRAME=300`. For the 4× MSAA Aranos window, use level 0,
`RC_SCENES=0 RC_MSAA=4 RC_CAPTURE_WINDOW=1` and the default frame 120.
Confirm that the device selected the requested samples in the game log.

### Endako energy fields

Walk straight into the first active field on the city route. Use the verified
v2.00 extraction path in your container for `RC_EXTRACTED`.

```sh
podman exec -e RC_EXTRACTED=/workspace/rerac2/work/render-validation/data-v200 \
  -e RC_LEVEL=3 -e RC_SCENES=0 -e RC_HERO_AT=326.8,242.5,126,0.55 \
  -e 'RC_PLAY_SCRIPT=18-155:stick 0 -1,156:stick 0 0' -e RC_PLAY_TRACE=1 \
  -e RC_SCREENSHOT_FRAME=144 -e RC_RESOLUTION=480 -e RC_HEADLESS=1 \
  -e RC_GL_VERTEX_DATA_TEXTURES=1 rerac2-dev \
  .devcontainer/capture.sh gles31 work/render-validation/endako-field-gles31
```

At frame 144 the blue field should cover the opening down to the floor.
Ratchet should stop near `(332.73, 246.13, 126.16)` with the stick still held.
To check the large crane gate and a small doorway, omit `RC_PLAY_SCRIPT` and
use `RC_HERO_AT=223,286,126.75,0.25` and `365,351,130,-1.315` respectively.

### Glass floors and walkable ledges

Build with `cargo dev-build --features rg40xxh,qa --locked` in the container.
These checks use a neutral stick and the handheld cutout and scenery options.
Use a fresh output directory for each run.

```sh
capture_surface() {
  local level=$1 pose=$2 output=$3
  shift 3
  podman exec rerac2-dev env RC_EXTRACTED=/workspace/rerac2/work/render-validation/data-v200 \
    RC_LEVEL="$level" RC_HERO_AT="$pose" RC_SCENES=0 RC_HEADLESS=1 RC_RESOLUTION=480 \
    RC_QA_TICKS=500 RC_QA_JOURNEY=1 RC_PLAY_TRACE=1 RC_SCREENSHOT_FRAME=84 \
    'RC_PLAY_SCRIPT=0-200:stick 0 0' RC_GL_VERTEX_DATA_TEXTURES=1 RC_FAST_ACTORS=1 \
    RC_FAST_EFFECTS=1 RC_WORLD_CUTOUTS=1 RC_COARSE_TIES=1 "$@" \
    .devcontainer/capture.sh gles31 "work/render-validation/$output"
}
prison=mission=3,mission=7,mission=8,mission=9,mission=10,scene=122,flag=41,scene=123
capture_surface 0 174.319,247,106.188,1.57 aranos-window
capture_surface 14 368.2,315,142.1,0 prison-hangar RC_QA_STARTING_PROGRESS="$prison" RC_GIVE_ITEMS=3,19
capture_surface 14 353.498,208.998,131.206,0 prison-lava RC_QA_STARTING_PROGRESS="$prison" RC_GIVE_ITEMS=3,19
capture_surface 18 241.51,400.23,117.99,1.57 damosel-walkway \
  RC_PLAY_FLY=1 RC_CAM=244.51,395.23,123.93,241.51,400.23,117.93
capture_surface 19 205.2752,437.7336,309.9141,1.57 grelbin-ridge
capture_surface 19 205.2752,437.7336,309.9141,1.57 grelbin-spires \
  RC_PLAY_FLY=1 RC_CAM=180,400,320,215,446,321
```

On both Aranos visits the panes should be visible underfoot, with the sky or
lava visible through them. On Damosel the walkway should curve around the
post and extend past Ratchet's feet. At the Grelbin ridge, look for ice
grain on the shaded slope and both boots above the ice. The trace should
settle at Z 309.85. From the field, compare the flared bases and spiral
edges of all three spires with `RC_COARSE_TIES=0`. Nearby silhouettes should
match. Distant scenery can still use simpler meshes. Compare glass with
`RC_FAST_ACTORS=0 RC_WORLD_CUTOUTS=0` and ledges with `RC_COARSE_TIES=0`.
The ground height in the trace should stay the same.

For Boldan, run the handheld QA branch `boldan-entrance-switch`. Check the
field clears after the switch and the controller crosses the arch. The
`boldan_gate_fits_its_arch_without_shortening_other_fields` test checks the
closed gate's collision width against the visible strands.

## Local verification

On the Radeon RX 5700 XT with Mesa 25.3.6, native ES 3.1 captured Aranos
with each shader-data path. With integer textures and zero requested storage
buffers, it also captured Oozla after the scripted walk and jump, the Aranos
ship screen, and the 1024×768 Aranos window with 4× MSAA. All 121 Oozla
gameplay trace entries matched the Vulkan control. Vulkan's final Aranos
and ship-screen captures matched the pre-port controls pixel for pixel.
Disabling `GL_OES_sample_variables` on Mesa exercised the single-sample
fallback for a requested 4× mode.

The extractor verified all 97 files from the NTSC-U v1.01 disc in the
standard `extracted/` tree. From a normal startup on ES 3.1 with zero
requested storage buffers, the game reached the main menu, entered Aranos
through New Game, and accepted gameplay input. A separate Aranos capture
showed readable pause-menu labels. The format and save tests read the v1.01
menu and font tables and round-trip the native save template.
These checks ran on the local Radeon with a private Wayland output.

The upstream v2.00 disc verified separately against its 96-file manifest.
It provided the reference for the nanotech glow, Gravity Bomb shockwave,
Mini-Nuke cloud and Spiderbot blast tables. In Aranos, the 17 table references
resolve 64 bytes later on v1.01 and the bytes match v2.00 at the relocated
addresses. The engine applies the revision offset before resolving the
tables for the active level. Earlier regression runs parsed all four effects
on Aranos and Maktar on each revision.
