//! The loaded level's copy of Aranos's overlay code and data. The weapon classes' code (the Gravity Bomb's hand
//! 0xce3, bomb 0xce4 and blast 0xce5 among them) is compiled into every level's overlay, so its tables sit at
//! other addresses on every level; the port names them by their Aranos (level 0) addresses and asks
//! [`LevelCode`] for the loaded level's (rc_formats::level_overlay: the level's copy of the function that forms
//! the address with `lui`/`addiu`, the same instruction pair read there).

use anyhow::{Context, Result};
use rc_formats::disc::boot::BootRevision;
use rc_formats::level_overlay::{LevelOverlay, Relocation};
use rc_game::moby::classes::{gravity_bomb, level26::veil, mini_nuke, nanotech, spiderbot};
use rc_game::{canopy, fx::fountain, water::ripple};
use std::sync::Arc;

/// Aranos's overlay (the reference) and the loaded level's.
struct LevelCode {
    reference: LevelOverlay,
    target: LevelOverlay,
}

impl LevelCode {
    /// Level `index`'s overlay with level 0's as the reference.
    fn parse(target: &[u8], reference: &[u8], index: u32) -> Result<LevelCode> {
        let target = LevelOverlay::parse(target).with_context(|| format!("level {index}'s overlay"))?;
        let reference = if index == 0 { target.clone() } else { LevelOverlay::parse(reference).context("level 0's overlay")? };
        Ok(LevelCode { reference, target })
    }
    /// Read the nanotech and weapon effect tables by their 2.00 Aranos addresses.
    fn with_effect_reader<R>(
        &self,
        relocation: &Relocation<'_>,
        revision: BootRevision,
        f: impl FnOnce(&dyn Fn(u32, usize) -> Option<Vec<u8>>) -> R,
    ) -> R {
        // The four effects share a block of Aranos data that starts 0x40 bytes later in 1.01.
        // Resolve the address in that revision before following it to the current level.
        let offset = match revision {
            BootRevision::Us101 => 0x40,
            BootRevision::Us200 => 0,
        };
        let read = |addr: u32, n: usize| {
            let mapped = relocation.data(addr.checked_add(offset)?)?;
            self.target.read(mapped, n).map(<[u8]>::to_vec)
        };
        f(&read)
    }
}

/// Immutable overlay tables prepared by the level loader and shared across respawns.
#[derive(Default)]
pub struct LevelEffects {
    pub canopy: Option<canopy::CanopyMesh>,
    pub nanotech: Option<Arc<nanotech::GlowTables>>,
    pub gravity_bomb: Option<Arc<gravity_bomb::DomeMesh>>,
    pub nuke: Option<Arc<mini_nuke::CloudMesh>>,
    pub spiderbot: Option<Arc<spiderbot::SphereMesh>>,
    pub veil: Option<Arc<veil::Mesh>>,
    pub ripple: Option<Arc<ripple::Tables>>,
    pub fountain: Option<fountain::Tables>,
}

impl LevelEffects {
    pub fn read(target: &[u8], reference: &[u8], index: u32, revision: BootRevision) -> Result<Self> {
        let code = LevelCode::parse(target, reference, index)?;
        let relocation = Relocation::new(&code.reference, &code.target);
        let own = |addr, len| code.target.read(addr, len).map(<[u8]>::to_vec);
        Ok(code.with_effect_reader(&relocation, revision, |read| Self {
            canopy: canopy::CanopyMesh::read(|addr| relocation.data(addr), own),
            nanotech: nanotech::GlowTables::read(read).map(Arc::new),
            gravity_bomb: gravity_bomb::DomeMesh::read(read).map(Arc::new),
            nuke: mini_nuke::CloudMesh::read(read).map(Arc::new),
            spiderbot: spiderbot::SphereMesh::read(read).map(Arc::new),
            veil: if index == 26 { veil::Mesh::read(&own).map(Arc::new) } else { None },
            ripple: ripple::read_tables(index as i32, &own).map(Arc::new),
            fountain: fountain::read_tables(index as i32, &own),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rc_formats::disc::boot::BootElf;

    #[test]
    fn effect_tables_relocate_for_the_disc_revision() {
        let root = rc_formats::test_data::root();
        let Ok(elf) = std::fs::read(root.join("SCUS_972.68")) else { return };
        let revision = BootElf::parse(&elf).unwrap().revision;
        let reference = crate::level_wad::overlay(&root, 0).unwrap();
        for level in [0, 2] {
            let target = crate::level_wad::overlay(&root, level).unwrap();
            let effects = LevelEffects::read(&target, &reference, level, revision).unwrap();
            let glow = effects.nanotech.expect("nanotech glow");
            assert_eq!((glow.verts.len(), glow.halo_quads.len()), (290, 32));
            let dome = effects.gravity_bomb.expect("Gravity Bomb shockwave");
            assert_eq!((dome.verts.len(), dome.quads.len()), (80, 64));
            let cloud = effects.nuke.expect("Mini-Nuke cloud");
            assert_eq!((cloud.stem.quads.len(), cloud.cap.quads.len()), (215, 143));
            let sphere = effects.spiderbot.expect("Spiderbot blast");
            assert_eq!(sphere.quads.len(), 48);
        }
    }
}
