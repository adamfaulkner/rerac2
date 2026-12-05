//! The loaded level's copy of Aranos's overlay code and data. The weapon classes' code (the Gravity Bomb's hand
//! 0xce3, bomb 0xce4 and blast 0xce5 among them) is compiled into every level's overlay, so its tables sit at
//! other addresses on every level; the port names them by their Aranos (level 0) addresses and asks
//! [`LevelCode`] for the loaded level's (rc_formats::level_overlay: the level's copy of the function that forms
//! the address with `lui`/`addiu`, the same instruction pair read there).

use anyhow::{Context, Result};
use rc_formats::disc::boot::BootRevision;
use rc_formats::level_overlay::{LevelOverlay, Relocation};
use std::path::Path;

/// Aranos's overlay (the reference) and the loaded level's.
pub struct LevelCode {
    reference: LevelOverlay,
    target: LevelOverlay,
}

impl LevelCode {
    /// Level `index`'s overlay with level 0's as the reference.
    pub fn load(root: &Path, index: u32) -> Result<LevelCode> {
        let target = LevelOverlay::parse(&crate::level_wad::overlay(root, index)?).with_context(|| format!("level {index}'s overlay"))?;
        let reference = if index == 0 { target.clone() } else { LevelOverlay::parse(&crate::level_wad::overlay(root, 0)?).context("level 0's overlay")? };
        Ok(LevelCode { reference, target })
    }

    /// Read the nanotech and weapon effect tables by their 2.00 Aranos addresses.
    pub fn with_effect_reader<R>(
        &self,
        revision: BootRevision,
        f: impl FnOnce(&dyn Fn(u32, usize) -> Option<Vec<u8>>) -> R,
    ) -> R {
        // The four effects share a block of Aranos data that starts 0x40 bytes later in 1.01.
        // Resolve the address in that revision before following it to the current level.
        let offset = match revision {
            BootRevision::Us101 => 0x40,
            BootRevision::Us200 => 0,
        };
        let relocation = Relocation::new(&self.reference, &self.target);
        let read = |addr: u32, n: usize| {
            let mapped = relocation.data(addr.checked_add(offset)?)?;
            self.target.read(mapped, n).map(<[u8]>::to_vec)
        };
        f(&read)
    }

    /// `f` with a reader of the loaded level's own addresses (the tables of a class of that level alone).
    pub fn with_own_reader<R>(&self, f: impl FnOnce(&dyn Fn(u32, usize) -> Option<Vec<u8>>) -> R) -> R {
        let read = |addr: u32, n: usize| -> Option<Vec<u8>> { self.target.read(addr, n).map(<[u8]>::to_vec) };
        f(&read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rc_formats::disc::boot::BootElf;
    use rc_game::moby::classes::{
        gravity_bomb::DomeMesh, mini_nuke::CloudMesh, nanotech::GlowTables, spiderbot::SphereMesh,
    };

    #[test]
    fn effect_tables_relocate_for_the_disc_revision() {
        let root = rc_formats::test_data::root();
        let Ok(elf) = std::fs::read(root.join("SCUS_972.68")) else { return };
        let revision = BootElf::parse(&elf).unwrap().revision;
        for level in [0, 2] {
            let code = LevelCode::load(&root, level).unwrap();
            code.with_effect_reader(revision, |read| {
                let glow = GlowTables::read(read).expect("nanotech glow");
                assert_eq!((glow.verts.len(), glow.halo_quads.len()), (290, 32));
                let dome = DomeMesh::read(read).expect("Gravity Bomb shockwave");
                assert_eq!((dome.verts.len(), dome.quads.len()), (80, 64));
                let cloud = CloudMesh::read(read).expect("Mini-Nuke cloud");
                assert_eq!((cloud.stem.quads.len(), cloud.cap.quads.len()), (215, 143));
                let sphere = SphereMesh::read(read).expect("Spiderbot blast");
                assert_eq!(sphere.quads.len(), 48);
            });
        }
    }
}
