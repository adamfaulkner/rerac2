# Local renderer probes

The OpenGL ES pbuffer probe originates in the first ReRAC port.
It compiles a GLSL ES 3.10 vertex shader that reads eight integer textures and
checks exact RGBA bytes from an integer framebuffer. Run it in the
[development container](../../docs/workflows/local-porting.md).

```sh
podman exec rerac2-dev sh -c '
  mkdir -p work/render-validation &&
  cc -std=c11 -Wall -Wextra -Werror tools/render/gles31-probe.c -o work/render-validation/gles31-probe -lEGL -lGLESv2 &&
  EGL_PLATFORM=surfaceless MESA_GLES_VERSION_OVERRIDE=3.1 work/render-validation/gles31-probe     > work/render-validation/gles31-probe.json
'
```

Pass `--storage` to test eight vertex shader storage blocks instead. This
mode requires the driver to advertise that many vertex blocks. Both modes log
the actual API, GLSL version, extensions, capabilities and readback result.
The probe does not exercise window presentation. For that, use the real game's
capture tool with `RC_CAPTURE_WINDOW=1`.
