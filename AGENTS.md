# Working in the ReRAC2 checkout

- Build and test on Linux in the dedicated rootless Podman environment in
  [local porting](docs/workflows/local-porting.md). The image keeps build
  dependencies off the host. Check with `cargo check-all`, and run Rust tests
  through the [test tiers](docs/workflows/testing.md).
- For renderer bring-up, use
  [the local validation skill](.agents/skills/rerac2-local-validation/SKILL.md).
  Keep paired captures and full logs in separate directories under `work/`.
- Use only the [NTSC-U v2.00 disc used on the RG40XX H](docs/workflows/game-data.md#development-reference)
  for reproduction and validation. Keep the ISO read-only. Run the
  extractor's verified setup once and reuse the extracted data. Keep the ISO,
  extracted assets, captures and user settings and saves out of Git.
