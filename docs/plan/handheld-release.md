# ReRAC2 handheld release plan

The first release targets **Anbernic RG35XX H and RG40XX H on AArch64 with muOS 2606.0 Andromeda**. The port uses the existing native GLES path and 640×480 profile. A GitHub ZIP installed through PortMaster is the first milestone. Catalogue acceptance is a separate milestone with its own eligibility and hardware requirements.

The player downloads `rerac2.zip` from GitHub, puts it into PortMaster’s `autoinstall` folder, opens PortMaster, copies in an ISO made from their own PS2 disc, and launches ReRAC2 from Ports. The launcher identifies the disc, extracts and verifies it locally with on-screen progress, then starts the game. Later starts use the verified extraction. Package updates, rollback, and ordinary removal preserve player files.

This investigation used read-only Git, source, local archive, ELF and existing test-evidence inspection, plus the referenced public documentation. Subsequent handheld tests established the compatibility target. The remaining GitHub release work covers redistribution, the public build, documentation and the downloadable artifacts.

## Implementation status

The `handheld/portmaster` branch has a private candidate for muOS 2606.0
Andromeda. On the RG40XX H the tests covered PortMaster install,
missing-disc feedback, interruption and retry, copying and verifying 96
files from a player-supplied NTSC-U v2.00 ISO, and starting without the ISO.
The cutscene memory fix passed New Game into playable Aranos. An update
and a second launch preserved the extracted data and the existing save
files. The updated ZIP reused the extraction from the previous test build.

The RG35XX H on Andromeda completed a fresh installation through
PortMaster, including the missing-ISO screen, all 96 files verified on-device,
and New Game into playable Aranos. The muOS input service exercised movement,
camera, pause, and return to Ports. The extracted-data inventory, new save,
and test settings matched after uninstall and reinstall. The device owner
confirmed the game worked after reboot. These results close handheld
qualification for the current sideload scope.

Two packaging runs from the same frozen inputs produced identical ZIPs.
A local source-to-ZIP build reproduced the engine, extractor and bridge
bytes from the tested package. The fork now includes the bridge sources,
release notice bundle and clean-tag build workflow. Release verification
compares independent builds of the selected tag. See the [release audit findings](../workflows/handheld-release-audit.md).

## What exists today

| Area | Evidence and what to reuse | Remaining work |
| --- | --- | --- |
| Git | Nested `rerac2/` checkout. Local `main` and `pi/main` at `41ea0e5387d833613a50c99eee4cbe0012b7acf5`. The local upstream tracking tip and merge base are both `ec5e276aaef145f8a81b0205778c359574a2cee2`. The fork is 288 commits ahead and zero behind **that local tracking tip**. Four inherited `v0.1.*-alpha` tags and many detached experiment and QA worktrees exist. | The worktree already had 12 tracked edits and two untracked QA routes. The edits include save, inventory, progression and QA changes. Preserve them and decide which belong in the first release. The upstream tracking tip was read locally; its freshness is unverified. |
| Build | [ARM build](../../tools/handheld/build-arm.sh) cross-builds `rerac2` and `rerac2-extract` with `--locked`, `rc-engine/rg40xxh`, Cortex-A53, ThinLTO and one codegen unit. It saves symbols, ELF reports, shader inventory, hashes, source status and patches. Archived candidates record Rust 1.99.1. [ARM checks](../../tools/handheld/check-arm.sh) already check ABI closure and run CLI contracts under QEMU. | [Private packaging workflow](../workflows/portmaster.md) requires a local-only Podman image and a frozen bridge from the first port. The ABI check also imports first-port code and needs its private firmware inventory and rootfs. A pinned container builds and packages from source. The exact bridge needs a cleared public source location. The firmware inventory and rootfs are used for local ABI checks. |
| PortMaster | [Wrapper](../../packaging/portmaster/ReRAC2.sh), [metadata](../../packaging/portmaster/port.json), [packager](../../tools/package/portmaster.py), and [device check](../../packaging/portmaster/device-check/README.md) already exist. The real ZIP layout includes the port folder, launcher, engine, ARM extractor, WGSL and bridge. Current metadata marks it experimental, AArch64, muOS, two analog sticks, commercial data required, and Westonpack 0.2. | The wrapper follows the card used for Ports and uses the muOS app handoff and pinned Westonpack. The player package handles first-launch disc extraction and preserves player data outside the managed port directory. Document the initial sideload path and keep the private developer package for pre-extracted data. |
| Extractor | [CLI](../../crates/rc-extract/src/main.rs) identifies plain ISO9660 disc images by serial and boot ELF SHA-1. Exact file lists, sizes and hashes live in [the disc tables](../../crates/rc-extract/data/). It streams chunks, writes verified files via `.partial` and writes `extract-info.json` last. `verify` re-reads the installed files. JSON lines provide disc identification, progress and terminal result. | ReRAC2’s current commands are `identify`, `extract`, and `verify` for players. The inherited `prepare` and `export` descriptions in [the launcher contract](launcher_contract.md) are for the original ReRAC. Current extraction replaces files in its output directory and removes the previous receipt before the space check. It must be staged for installation or repair. |
| Handheld runtime and state | [Launcher](../../packaging/portmaster/run-port.py) runs private Weston, seatd, X11/EGL and native Mali with muOS controls, audio, RAM staging/logging, a read-only data mount, a play lock and a thermal watchdog. The legacy paths are `rerac2/data/`, `rerac2/memcard/` and `rerac2/settings.toml`. Engine overrides already exist via `--data-dir`, `RC_SAVE_DIR` and `RC_SETTINGS_FILE`. | The player layout uses `ports/rerac2-user/` outside the managed package. Preserve the separate developer paths and use the existing handheld results for launch and state preservation. |
| Development and performance | [Local Podman workflow](../workflows/local-porting.md), [H700 workflow](../workflows/h700-local.md), [SSH updater](../../tools/handheld/update-port.py), [remote update](../../tools/handheld/update_port_remote.py), [benchmarks](../workflows/portmaster.md#time-gameplay-on-the-handheld) and [campaign QA](immortal-qa.md) cover substantial local and on-device work. `work/handheld/rg40xxh-30fps/qualified-native.txt` records 90-second historical runs of 30.57–38.68 FPS averages on Endako, Maktar, Oozla and Aranos, around 60 Hz simulation, with successful exit. | Treat historical numbers as baseline evidence tied to their build, routes and runtime. Use those receipts for claims about routes and frame timing. Keep SSH, PGO, RAM-backed candidates, shader-cache experiments and captures available to developers. |
| Release tooling | [Desktop workflow](../../.github/workflows/release.yml) packages tag-based desktop builds, supports manual tagging inputs and can dispatch an upstream website build. PortMaster packaging already produces `SHA256SUMS` for its ZIP. | Desktop builds have no ARM handheld lane and follow a different layout. The desktop allow-list lacks license payloads. The private PortMaster ZIP has partial notices and permits optional shader seeds. Existing automation allows asset clobbering and has upstream-specific side effects. |

### What to take from Halo CE

- Halo’s release pages distinguish Knulli, PortMaster and Batocera PC downloads. The `v2026.11.15` expanded assets list shows an individual SHA-256 for each platform ZIP and separate GitHub source downloads. Its own PortMaster package is a sideloaded app with a launcher, port directory, metadata, screenshot and controls. ReRAC2 can start with one platform ZIP and use the same clear distinction between the download to copy and the input supplied by the player. [Halo release assets](https://github.com/kirklandsig/halo-ce-anbernic-rg35xx/releases/expanded_assets/v2026.11.15) · [Halo installation guide](https://github.com/kirklandsig/halo-ce-anbernic-rg35xx/blob/main/docs/INSTALL.md)
- Halo’s launcher runs extraction on the device, displays missing-disc and copy errors on screen, and supervises the extraction child. Its XDVDFS reader checks the game files, image bounds and free space, copies via temporary files and tracks completed maps for retries from the same image. The launcher explains the first boot’s later cache initialization and the docs explain where settings and saves persist. For ReRAC2 use the existing PS2 ISO parser with its exact file-hash checks, a separate staging directory and a known-good active dataset. [Halo launcher](https://github.com/kirklandsig/halo-ce-anbernic-rg35xx/blob/main/port/knulli/Halo.sh) · [Halo extractor](https://github.com/kirklandsig/halo-ce-anbernic-rg35xx/blob/main/port/knulli/halo_extract.py)
- Halo documents a pinned upstream commit and a build recipe, uses firmware SDL2/Mali at runtime and offers user-confirmed updates. Its published recipe takes a device SDL2 library at link time. ReRAC2’s clean build should be achievable on a fresh host using publicly available inputs, and the first handheld release should use PortMaster ZIP reinstalls for updates. That keeps online and offline installation on one supported path. [Halo source build and runtime](https://github.com/kirklandsig/halo-ce-anbernic-rg35xx#build-from-source) · [Halo release notes](https://github.com/kirklandsig/halo-ce-anbernic-rg35xx/releases)

## 1. Preserve the fork and establish a dedicated branch

**Work**

1. After implementation is authorized, record the baseline commit, upstream base, private backup ref, dirty tracked/untracked work, and frozen candidate/test evidence. Inventory the detached worktrees and protect any unique experiment tips and dirty differences in private backups. Keep `work/`, `target/`, `extracted/`, local containers/volumes, disc images and player files in their local roles. Preserve evidence by reference and hash where useful. Review evidence before copying any of it outside the private workspace.
2. Create a dedicated `handheld/portmaster` branch from the current fork lineage. Use a separate implementation worktree if the current checkout is still dirty. Include intended unfinished changes through normal follow-up commits when reviewed and ready. Keep the existing commit graph and the private backup. Verify the release target and its reachability before sending Git objects anywhere.
3. Keep upstream as the fetch/comparison remote and give the eventual GitHub fork a distinct publishing remote. Record the upstream URL, exact base and the renderer patch revisions in a short maintenance note. Group new implementation work around the launcher, packaging, and platform adapters. Retain desktop/Apple Silicon behavior and the local development and test entry points.
4. For a future upstream refresh, resolve and record a new upstream tip in a separate trial worktree/branch. Review the incoming diff, use `git rebase --onto <new-base> <old-base>` on that trial branch to replay the port range, inspect the resulting range with `git range-diff`, and run the release, save and graphics matrix before promoting it. Keep published release tags pointing at their original builds. Today's work uses the existing upstream base.

**Dependencies and risks** — Phase 2 audits the commits this fork adds to the published upstream base. The private backup remote is part of the recovery story, and remote configuration and private worktree refs are outside the public source list. The working save/progression changes and distinct experiment commits can be lost if someone starts from a clean clone without first recording them.

**Acceptance** — Dedicated branch retains the working history, base and intended changes. Original development checkout and experimental worktrees/evidence are available. Future maintainers can locate the upstream base and enumerate the port range. Publication uses explicit branch/tag refspecs after clearance.

## 2. Audit fork additions and downloadable ZIPs

Use `ec5e276aaef145f8a81b0205778c359574a2cee2`, the verified public ISC
upstream tip, as the baseline. Scope source provenance to the fork's
additional commits and scope package review to every downloadable member,
including statically linked dependencies and generated files.

- Keep all player's files, debug captures, generated native shader caches,
  private PGO data and firmware libraries outside the public download.
- Preserve attribution and source pins for the renderer dependencies, the
  ReRAC bridge and seatd. Package the embedded Fira Mono notice and
  OpenGOAL attribution. Include Rust and all reviewed Cargo notice texts.
- Match the license bundle and SBOM to the release Cargo.lock, Rust
  toolchain and tagged inputs. Verify the final archive member allow-list,
  contents, file modes and SHA-256 checksum. The
  [release audit](../workflows/handheld-release-audit.md) records the review.

**Acceptance** — The additions and download are attributable to the
documented sources and their applicable notices. PortMaster and firmware
provide the external runtime libraries. The player's ISO stays on their
handheld.

## 3. Make the handheld build reproducible

**Work**

1. Add a public ARM builder recipe alongside `tools/handheld/` and a documented packaging entry point. Recreate the proven `build-arm.sh` configuration with a pinned host image digest, Rust version and target, cross GCC/LLVM/linker and binutils, SDK package versions/hashes, and deterministic sysroot construction. Inspect the old `handheld-linker` inputs and sysroot versions first. Use pinned, publicly obtainable packages or build from their published source. Use redistributable SDK inputs for link-time libraries and test against the supported firmware at runtime. If an actual firmware image is necessary for validation, fetch or obtain it separately through its official channel and build the test index locally. Document which steps require network access and how to repeat them with verified cached inputs.
2. Reproduce the audited bridge from source in that recipe. Pin the first ReRAC source commit if public and equivalent, or carry the cleared minimal sources under version control with their build recipe and notices. Trace the shim and seatd closures and produce the bridge manifest expected by [`build-portmaster.sh`](../../tools/handheld/build-portmaster.sh). Keep a record of the exact Westonpack artifact, runtime path translation, module and firmware hashes used in testing. Remove the runtime helper’s private-path text replacement from the release build by exposing the image path through its interface. Keep shared runtime reads scoped to the selected, verified runtime.
3. Build from a clean checked-out tag with `Cargo.lock` and `--locked`. Pin all dependency sources and verify checksums. Preserve the tested product feature set and compare built payloads against the tested candidate. Keep private PGO/QA profiles and symbols available locally. Use the existing Cortex-A53 optimized configuration for release; if measured performance depends on PGO, first design a public recipe using a documented, reproducible training workload and clear its provenance under Phase 2.
4. Extend [`portmaster.py`](../../tools/package/portmaster.py) with a release-only positive inventory, no symlinks, a clean source requirement, and deterministic ZIP timestamps, path order, modes, compression/tool versions and metadata. Normalize build paths and timestamps. Include version, source commit, upstream base, toolchain/bridge/runtime identifiers, and hashes of the exact engine, extractor, shaders, launcher and bundled support files. Keep the existing developer candidate, symbol and update flows usable. Add an SPDX or CycloneDX SBOM and a separate reproducible license/notice report. Stage only the audited files and verify the ZIP against its detached inventory after generation.
5. Extend `check-arm.sh` or provide its audited public equivalent with explicit dependencies. Check both product binaries, bridge executables and shims with `readelf` and an inventory of transitive and runtime-loaded dependencies. Test loader, CPU instructions, Python version and permissions against the target image. Use static inspection and QEMU for ABI checks, and use the recorded hardware results for EGL, ALSA, controllers, PortMaster helpers and game launch. Derive the final `min_glibc` from that closure and supported firmware. Preserve the existing device-check as a development tool, or qualify it separately if offered as a user download.

**Dependencies and risks** — Phase 2 must clear ship inputs. The pinned bridge source is tracked in the fork. Complete the independent clean-build comparison for the release tag. The pinned builder uses a Debian sysroot, and firmware libraries are device inputs. Differences in libc or SDL/EGL ABI, cache performance and CI build memory may surface when moving away from the developer image. Record both the dependency version and content digest when a name can be reused upstream.

**Acceptance** — Two independent, fresh Linux builds of the same source tag using the documented public inputs produce the same SHA-256 for `rerac2.zip` and its payloads. Investigate byte differences before calling it reproducible. An external builder can complete the recipe without a private container, backups, firmware harvested over SSH, or any game disc. The ZIP, SBOM, notices and ELF reports agree with the shipped bits.

## 4. Install through PortMaster and extract on the handheld

The player ZIP contains `ReRAC2.sh` and `rerac2/`. The
[wrapper](../../packaging/portmaster/ReRAC2.sh) finds the Ports card and
preserves the muOS app handoff. [PortMaster metadata](../../packaging/portmaster/port.json)
requests Westonpack 0.2. PortMaster installs the launcher and binaries.
The launcher reads the player's ISO on the handheld.
[PortMaster installation](https://portmaster.games/installation/installing-ports/) · [Runtime guide](https://portmaster.games/installation/runtimes/)

- [Disc setup](../../packaging/portmaster/disc_setup.py) uses
  `ports/rerac2-user/disc/` on the Ports card. It accepts one regular
  `.iso` and checks the disc with `rerac2-extract identify --json`.
  The sideload accepts North American PS2 revision 2.00. The extractor
  also recognizes revision 1.01 for development.
- The launcher holds the player lock, checks available space, and
  consumes the extractor's streaming JSON for identification, copy, and
  verification messages. After successful verification it promotes the
  staging directory on the same card. Later launches use the verified
  data receipt and load the game from the existing extraction. The ISO
  can stay in the inbox or be removed after setup.
- The validated v2.00 extraction contains 96 files totaling
  3,807,638,923 bytes. The player guide allows 9 GiB before copying the ISO
  or 5 GiB once it is on the card.

**Initial sideload acceptance** — Phase 6 records the completed installs,
first-launch extraction, and gameplay. The remaining package check is to
review the files and PortMaster metadata from the final release build.
Catalogue runtime and firmware compatibility belong to Phase 9.

## 5. Preserve player state through updates and removal

PortMaster manages the launcher and `ports/rerac2/`. The ISO inbox,
verified game data, `memcard/`, and `settings.toml` live under
`ports/rerac2-user/`. The [player guide](../../packaging/portmaster/player-install.md)
explains which files to back up and how to reinstall with the player
directory intact. [HarbourMaster uninstall implementation](https://github.com/PortsMaster/PortMaster-GUI/blob/main/PortMaster/pylibs/harbourmaster/hm_install.py#L481-L568)

- A same-format package update reuses the verified game data. The
  launcher checks packaged files, sets the save and settings paths, and
  retains the existing player files. PortMaster removal leaves the
  player directory available to a later install.
- First launch can copy saves and settings from the private layout when
  the persistent destination is absent. With an empty disc inbox it can
  also copy and verify legacy game data. The existing legacy files stay
  in place during import. Developer SSH tooling remains available for
  the private layout.
- Future data or save format changes need a versioned migration and an
  explicit backup path. Track package revisions separately from data,
  save, and settings formats so ordinary updates keep the existing
  player files.

**Initial sideload acceptance** — The device runs recorded a same-format
update and PortMaster removal and reinstall with the player directory
preserved. Phase 6 links those outcomes to the tested handheld scope.

## 6. Handheld qualification

Clean PortMaster installations are complete on RG35XX H and RG40XX H with
muOS 2606.0 Andromeda and a North American v2.00 disc. Together the runs
covered on-device extraction and verification, starting the game, returning
to Ports and preserving player files through updates or removal and
reinstallation. The RG35XX H owner confirmed gameplay after reboot.
Retain the private receipts and report the tested hardware and firmware in
the release notes. Card placement belongs in the receipts.

For the GitHub artifact, verify the final source revision, package inventory,
checksums, licenses and ELF closure in the build environment. Keep the
recorded hardware claims scoped to the tested builds and configurations.
Catalogue submission has its own separate eligibility and test requirements.

## 7. Write player-facing documentation

**Work**

- Update [root README](../../README.md) and [package README](../../packaging/portmaster/README.md) with a visible Releases link, a tested hardware/firmware table, the requirement for a player-owned original PS2 disc and plain supported ISO, and the short ZIP → PortMaster → ISO → Ports flow. Explain how to create the input folder on the card PortMaster uses for Ports. State that PortMaster installs the program and the launcher extracts the disc. Give measured space and first-start times, controls, how to quit and save, and when the ISO can be removed. Explain the official Westonpack online/offline setup and how to refresh Ports on muOS. Identify the project as an unofficial fork and credit ReRAC contributors, Insomniac Games and applicable third parties using the audited attribution.
- Add separate short guides in `docs/workflows/` for player setup and troubleshooting and a source-build/release guide. Include plain-text equivalents for paths or instructions shown in images. Cover bad ZIP or wrong folder, missing runtime or menu entry, wrong revision/image, read-only or full storage, interrupted setup/reinstall, black screen/long first boot, controller/quit, log location, data repair, intentional removal, update, rollback, backup and restore. Keep desktop/build/instrumentation instructions for developers and link to them from the README. Keep screenshot/cover art and public logs subject to the Phase 2 review.
- Provide an issue template that requests package version/hash, device, firmware, PortMaster and Westonpack versions, disc revision, filesystem/free space, setup phase and a redacted log. Ask for a description of the error; game files, save dumps, ISOs, keys and proprietary traces stay private.

**Dependencies and risks** — Measurements, exact path conventions and support matrix from Phases 4–6; attribution from Phase 2. The root README and player guide now describe the handheld install flow.

**Acceptance** — The player guide explains installation, updates and save preservation using the names and paths the release provides. A third party can follow the source build guide without the original development machine.

## 8. Publish the fork and GitHub downloads

**Work**

1. After the exact export is cleared, create or designate a GitHub fork in the intended account, set the published handheld branch appropriately, and identify the upstream project and base. Push the explicitly reviewed branch/tag set and inspect what the GitHub repository and generated tag source archives expose. Keep upstream links and the checked-in license. Review Actions activation, fork settings and branch/tag protections before authorizing the first publish. [GitHub Releases documentation](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases)
2. Use annotated, fork-specific tags such as `handheld-v0.1.6-r1`, where `0.1.6` matches the workspace and `r1` is the handheld package revision. Increment the package revision for packaging changes without an engine version bump. Keep `rerac2.zip` as the PortMaster asset for compatibility and put version and hardware in the release title and ZIP manifest. Publish `SHA256SUMS`, SBOM, notices/source deliverables if required, and readable notes with supported combinations, disc requirements, installation, known issues and rollback. Use prerelease status for the first tested release. Keep older releases available for users to reinstall when rollback is compatible.
3. Add a dedicated handheld GitHub Actions workflow for build/check and a protected publish stage. Give build jobs read-only access, pin actions by commit and inputs by digest, and use no game data, private archives or device credentials. Verify that the tag resolves to the approved commit on the release branch. Run the exact build, scans and package validation from earlier phases. Produce a draft from the tested artifact digest; promote only after matching physical QA records and rights review. The publish job alone needs release write permissions. Leave upstream desktop tag semantics alone and keep the handheld workflow independent of upstream site dispatch. Apply immutable release controls where available and issue a new revision for fixes in place of replacing files used by players. [GitHub Actions secure use](https://docs.github.com/en/actions/reference/security/secure-use)
4. Check the public download path from outside the maintainer account. Verify the downloaded SHA-256, metadata and exact ZIP contents, and check that the release links guide players to the ZIP they should copy. Keep a record of the published asset IDs, checksums, provenance and existing hardware test receipts.

**Dependencies and risks** — Reviewed fork additions, reproducible build, existing handheld results, notices and docs. A branch push shares its ancestry and a tag can trigger inherited workflows. Source archives, Actions outputs and release attachments all count as public distribution. GitHub’s source ZIP and prepared PortMaster ZIP serve different audiences.

**Acceptance** — A logged-out user can obtain the tagged source and standalone `rerac2.zip`, verify its SHA-256, and follow the tested no-game-data installation flow. Automation re-creates the candidate from the public tag and records the build/test inputs associated with the release.

## 9. Prepare an official PortMaster catalogue submission

**Work**

1. Check eligibility with PortMaster maintainers early, after the relevant Phase 2 provenance review. Provide the upstream source link, how the Rust code was produced, analysis/decompilation sources and permissions, and what is actually in the binary and ZIP. Do not describe ReRAC2 as clean-room unless the evidence supports that. This checkout’s disassembly-based documentation and `Codex` authorship metadata warrant a candid classification discussion. The currently published repository guidance treats clean-room engines differently from decomps, requires vetted decomps and excludes AI-generated decomps/recomps, leaked code, and prebuilt translated game code. Confirm whether the port qualifies, whether upstream maintainer consent is needed, and whether it belongs in `PortMaster-New` or `PortMaster-MV-New`. A successful GitHub sideload gives no automatic route to acceptance. [PortMaster catalogue policy](https://github.com/PortsMaster/PortMaster-New/blob/main/AGENTS.md) · [Multiverse repository](https://github.com/PortsMaster-MV/PortMaster-MV-New)
2. If eligible, prepare a catalogue staging tree from the same source recipe. Follow current naming/layout and reserve a unique `rerac2` identifier. Supply `port.json`, `README.md`, `gameinfo.xml`, launch script, cleared on-device screenshot, and the inner port directory and notices. The current guidance calls for a 640×480 screenshot within 100 KB, optional cover, and valid gameinfo image/script paths. Get explicit guidance if no genuine on-device capture can be cleared. Adopt current architecture-suffixed binaries, PortMaster runtime keys, controller/exit helpers and persistent save bindings as required. Use a short standard launch wrapper, current PortMaster runtime mounting/cleanup and capability checks. Confirm how to preserve the tested muOS handoff and first-run extractor with the maintainers. Check shell syntax, LF, file modes and size limits and use the current validators, including `tools/build_release.py --do-check`. [Packaging guide](https://portmaster.games/packaging/) · [Submission repository](https://github.com/PortsMaster/PortMaster-New)
3. Open a testing thread in PortMaster’s `#testing-n-dev` at the authorized submission stage. The current matrix includes AmberELEC, dArkOS, muOS, Knulli, ROCKNIX Libmali and ROCKNIX Panfrost and 640×480. Check the exact template at submission for higher-resolution coverage and optional Adreno/other modes. The existing muOS app handoff, firmware libraries and bridge are substantial portability work. Map device/driver behavior and recruit testers to record first-launch, input, save, exit, upgrade, uninstall and performance. Record failures and untested configurations explicitly and agree any test exceptions with the reviewers. [Current submission template](https://github.com/PortsMaster/PortMaster-New/blob/main/.github/PULL_REQUEST_TEMPLATE.md)
4. Use the approved destination’s sparse checkout and a dedicated PR branch. Submit only the port’s files, with audited notices, exact source/ZIP link, the testing thread, and accurate authorship/AI disclosure. Remain on the same PR for fixes. After acceptance verify catalogue install, update and removal against previous sideload state. Maintain matching identifiers, data paths and supported versions across the two release channels.

**Dependencies and risks** — Catalogue eligibility and multi-firmware support are open. The public history may be cleared for redistribution yet still fail catalogue policy. Broader app handoff, graphics/input portability, a cleared screenshot and maintainer review are required by this milestone. Keep the supported GitHub sideload usable independently of submission.

**Acceptance** — Maintainers confirm classification and the destination, validation passes, documented physical test coverage meets their requirements, and a merged catalogue entry successfully installs, upgrades and removes the package while retaining player state. If declined, record the specific reason for future review and keep the GitHub workflow for supported hardware.

## Release order

| Milestone | Required evidence |
| --- | --- |
| Preserve the baseline | Phase 1 protects source, local edits, the dev setup and experiments. Phase 2 identifies which history and inputs can become public. |
| Produce a private release candidate | Phases 2 and 3 close source, runtime and package provenance and produce independent matching builds. Phases 4 and 5 finish setup and persistence together. |
| Publish a GitHub prerelease | Use the completed handheld results from Phase 6 and the player guide from Phase 7. Phase 8 publishes the audited source tag and checksummed ZIP after source clearance and build verification. |
| Submit to a catalogue | Phase 9 completes eligibility review, packaging and broader community testing with the selected maintainers. |
