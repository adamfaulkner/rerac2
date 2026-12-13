# Handheld release audit

The GitHub sideload is scoped to RG35XX H and RG40XX H on muOS 2606.0
Andromeda with a North American Going Commando v2.00 disc. The completed
handheld checks and remaining release phases are recorded in the
[handheld release plan](../plan/handheld-release.md).

## Branch and source

The public upstream `main` ref was independently confirmed at
`ec5e276aaef145f8a81b0205778c359574a2cee2`. The source review covers the
additional commits on `handheld/portmaster` and the packaged content. The
fork retains the published ISC upstream history as its baseline.

| Item | Evidence and disposition |
| --- | --- |
| Fork-only history | The 296 commits through `822962f2` introduced 1,520 distinct blobs. A binary-header and filename scan found no binary payloads in those commits. Common credential signatures and Git LFS pointers had no matches. The inherited ReRAC and ReRAC2 logos have no fork-only changes and are absent from the install ZIP. |
| Disc support | The new v1.01 disc table has paths, sizes and hashes. The supported v2.00 ISO is opened locally. The reviewed arena and banner changes load wave tables and strings from that user's disc. Disc-backed test assertions contain short UI identifiers and prefixes. The release builds application binaries without the test harness. |
| Rendering and video | The fork changes WGSL, the native renderer, and stream parsing and playback. The editable shaders ship with the engine. Firmware, the native driver shader cache, and the player's movie streams are external to the ZIP. |
| OpenGOAL | The original VU disassembler carried an ISC notice. The current VAG code references OpenGOAL's decoder and pitch calculations. The ZIP retains the [OpenGOAL ISC notice](../../packaging/portmaster/licenses/LICENSE.OpenGOAL.txt). |
| Vendored render code | Bevy Render 0.19.1, Naga 29.0.4 and wgpu-hal 29.0.4 were compared to the source archive hashes in [vendor/README.md](../../vendor/README.md). The original MIT and Apache-2.0 notices match the crate archives. The GLES changes and Bevy allocation and readback changes remain in the fork. |

## Build inputs and package

| Item | Evidence | Release disposition |
| --- | --- | --- |
| Bridge | Two clean builds of the verified first-ReRAC source export and pinned seatd archive produced byte-identical files, including a match to the tested bridge. The first-ReRAC sources are eight files plus ISC license at revision `de470c622f237cb34f9c48b3fa2e7a0ee1db765f`. seatd 0.8.0 is pinned to `3e9ef69f14f630a719dd464f3c90a7932f1c8296` and comes with its MIT notice. | The exact nine files are vendored with their ISC notice. Git tracks the shims and helpers back to this fork maintainer’s first-ReRAC handheld work. The public build verifies every file against the tested source inventory. [ReRAC license](https://github.com/re-rac/rerac/blob/main/LICENSE) |
| Locked Cargo graph | The AArch64 dependency graph comprises 380 components. Of these, 324 are reachable through normal target edges without proc macros. All 372 registry archives matched the lockfile. Crate sources supplied notices for 359 entries. Commit-pinned repositories supplied 21 additional notice files covering 14 entries. The workspace ISC text supplies the notice for five ReRAC2 entries. The draft inventory uses the canonical Apache-2.0 and CC0-1.0 texts for the Cargo declarations of `constgebra` 0.1.4 and `hexf-parse` 0.2.1 respectively. | The release includes the Cargo notice bundle with the mixed-license terms preserved, the official Rust 1.99.1 library copyright inventory, and a CycloneDX inventory. The build verifies the notice hashes, toolchain and Cargo.lock. The ARM normal graph and the build or proc-macro graph have separate scope entries in the inventory. The candidate already includes the Bevy Fira Mono subset's OFL notice. [Bevy font notice](https://github.com/bevyengine/bevy/blob/b56fc29d3016e641754765244b5ba3f9cc504671/assets/fonts/FiraMono-LICENSE) |
| Device runtime | The engine ELF directly needs libc, libgcc, libasound, libudev and the AArch64 loader. The extractor needs libc and libgcc. The engine, extractor, seatd and both shims directly import GLIBC symbols up to 2.34. Westonpack 0.2, the muOS PortMaster module, Crusty, and the device libraries are runtime inputs. | Keep the device and PortMaster runtime libraries external. The launcher verifies the pinned runtime and muOS module. Keep the configured 2.38 compatibility floor pending review of the complete runtime closure. [PortMaster runtime installation](https://portmaster.games/installation/runtimes/) |
| Reviewed package | The RG35XX H test ZIP had 49 files. Two repacks from the frozen ARM binaries and independently built bridges matched byte for byte. The current repack changes the player guide and adds the OpenGOAL license. Its other members match the tested ZIP, including the binaries and launcher. | Compare the final downloaded ZIP to the build's `ZIP-CONTENTS.json` and `SHA256SUMS`. The reviewed payload consists of the port, shaders, runtime helpers, metadata and notices. Keep each player's ISO, extraction and saves on their device. |

The end-to-end source build completed in the pinned container with the
local bridge export and a copied Cargo cache and target tree. Cargo rebuilt
the engine and extractor. Both binaries and all bridge payloads matched
the tested package byte for byte. The ZIP from that run changed only the
player guide and source receipt. The current repack also adds the OpenGOAL
notice. Independent cold builds of the selected tag verify the downloadable archive. Keep the build records and historical
handheld receipts alongside the final artifact digest. [Build the player package](portmaster.md#build-the-player-package)

## Prepare the GitHub prerelease

Use a fork-specific tag such as
`handheld-v0.1.6-r1` on the approved source commit. Keep the dedicated
`handheld/portmaster` branch, link its upstream, and use the compiled ZIP's
exact digest in the release record. The existing desktop workflow's
`v*` tags have a different packaging and publishing path.

The draft release should attach `rerac2.zip`, `SHA256SUMS`,
`ZIP-CONTENTS.json` and the completed dependency inventory. Bundle the
applicable license texts in the ZIP. Link the
[player install guide](../../packaging/portmaster/player-install.md) and
[troubleshooting](handheld-troubleshooting.md), name the tested firmware
and disc revision, and identify `rerac2.zip` as the download for PortMaster.
The public-artifact check consists of verifying the links, downloaded
digests and archive contents. Catalogue submission follows the separate
[PortMaster phase](../plan/handheld-release.md#9-prepare-an-official-portmaster-catalogue-submission).

With the approved tag already on the fork, set `fork`, `tag`, `artifact`,
`release_notes`, and `sbom` to the reviewed repository, tag and local paths.
Compare the approved tag commit to `rerac2/build.json` inside the ZIP and confirm the build came from a clean source tree. The CLI verifies the remote tag exists and uploads the files to a draft.
[GitHub CLI release flags](https://cli.github.com/manual/gh_release_create)

```sh
(cd "$artifact" && sha256sum -c SHA256SUMS) &&
  gh release create "$tag" --repo "$fork" --verify-tag --draft --prerelease \
    --title "ReRAC2 ${tag#handheld-} for PortMaster" --notes-file "$release_notes" \
    "$artifact/rerac2.zip#Download for PortMaster" "$artifact/SHA256SUMS" \
    "$artifact/ZIP-CONTENTS.json" "$sbom"
```
