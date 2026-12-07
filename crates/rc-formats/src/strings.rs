//! Level message text (help boxes, banners, subtitles) from the `gameplay_ntsc` / `gameplay_pal` file.
//! Spec: docs/plan/hud_text.md §5.
//!
//! The gameplay header word at `+0x10 + 4·lang` points to a text block (the level loader 0x255958 copies the
//! block of the current language to the level heap and relocates it):
//!
//! ```text
//! u32 count, u32 size
//! count × { s32 text_offset (from the block start), s32 id, s32 help_audio (-1 none; voice = audio + 30000), s32 0 }
//! NUL-terminated strings
//! ```
//!
//! `msg_string__Fi` (0x2259e8) looks an id up with `Help_FindIndex` (0x225978): a linear scan, first match,
//! "Paradox! This message does not exist" when absent.

use crate::buf::{invalid, Buf, Result};
use crate::disc::boot::BootRevision;

/// Languages as the game numbers them (`0x15ed88`); 1 is unused (its block is empty on the disc).
pub mod lang {
    pub const ENGLISH: u32 = 0;
}

/// Language slots in the gameplay header (+0x10 .. +0x2c).
pub(crate) const LANGUAGE_SLOTS: u32 = 8;

/// One text entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub(crate) id: i32,
    /// Bytes up to (not including) the NUL, control codes kept (§5 "Encoding").
    pub text: Vec<u8>,
    /// Help voice clip index, −1 = none.
    pub(crate) help_audio: i32,
}

/// Parses one text block (`count`, `size`, entries, strings) starting at byte 0 of `block`.
pub(crate) fn parse_text_block(block: &[u8]) -> Result<Vec<Message>> {
    let b = Buf(block);
    let count = b.u32(0)? as usize;
    let size = b.u32(4)? as usize;
    if count > 0x10000 { return invalid("implausible text block count"); }
    let body = b.sub(0, size.max(8), "text block")?;
    let mut out = Vec::with_capacity(count);
    for k in 0..count {
        let e = 8 + 16 * k;
        let (off, id, audio) = (body.i32(e)?, body.i32(e + 4)?, body.i32(e + 8)?);
        let Ok(off) = usize::try_from(off) else { return invalid("negative text offset") };
        let tail = body.tail(off, "message text")?.bytes();
        let Some(end) = tail.iter().position(|&c| c == 0) else { return invalid("message text without NUL") };
        out.push(Message { id, text: tail[..end].to_vec(), help_audio: audio });
    }
    Ok(out)
}

/// The messages of language `lang` from the decompressed gameplay file (empty for a language slot with no
/// entries).
pub fn parse_strings(gameplay: &[u8], lang: u32) -> Result<Vec<Message>> {
    if lang >= LANGUAGE_SLOTS { return invalid("language out of range"); }
    let off = Buf(gameplay).u32(0x10 + 4 * lang as usize)? as usize;
    parse_text_block(Buf(gameplay).tail(off, "text block")?.bytes())
}

/// `Help_FindIndex`: index of the first entry with `id`.
pub fn find_index(messages: &[Message], id: i32) -> Option<usize> { messages.iter().position(|m| m.id == id) }

/// Resolve a gameplay text ID used by the port's code. The shared 1.01 block was numbered
/// 0x16a higher through the Gadgetron memory-card notice. IDs taken from disc records
/// already use their own revision's numbering and should go through [`find_index`].
pub fn canonical_text(messages: &[Message], id: i32, revision: BootRevision) -> Option<&[u8]> {
    let id = if revision == BootRevision::Us101 && (0x2be4..=0x312c).contains(&id) {
        id + 0x16a
    } else {
        id
    };
    find_index(messages, id).map(|i| messages[i].text.as_slice())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disc::{
        boot::BootElf,
        level::{LevelWad, LevelWadReader, Lump, Part},
        menu_tables::MenuTables,
    };
    use std::fs::File;

    #[test]
    fn gameplay_text_resolves_canonical_arena_and_raw_item_ids() {
        let root = crate::test_data::root();
        let Ok(elf) = std::fs::read(root.join("SCUS_972.68")) else { return };
        let revision = BootElf::parse(&elf).unwrap().revision;
        let open_level = |level| {
            LevelWadReader::new(File::open(root.join(format!("G/LEVEL{level}.WAD"))).unwrap()).unwrap()
        };
        let reference = open_level(0).lump(Lump::Overlay).unwrap().unwrap();
        for (level, first_challenge, name) in [
            (2, 0x2dde, &b"Battle for the \x0cElectrolyzer\x08"[..]),
            (11, 0x2dfc, &b"Battle for the \x0cGravity Boots\x08"[..]),
        ] {
            let bytes = std::fs::read(root.join(format!("G/LEVEL{level}.WAD"))).unwrap();
            let wad = LevelWad::parse(&bytes).unwrap();
            let gp = crate::wad::decompress(wad.part_bytes(Part::Gameplay).unwrap().unwrap()).unwrap();
            let messages = parse_strings(&gp, lang::ENGLISH).unwrap();
            let canonical = |id| canonical_text(&messages, id, revision).unwrap();
            assert_eq!(canonical(0x2dd2), b"\x12 Enter the Battle Arena ");
            assert_eq!(canonical(0x2df6), b"round");
            assert_eq!(canonical(first_challenge), name);
            assert_eq!(canonical(0x2be4), b"\x10 Toggle");
            assert!(canonical(0x312c).starts_with(b"If you have a Memory Card (PS2)"));
            assert_eq!(canonical(0x312d), messages[find_index(&messages, 0x312d).unwrap()].text.as_slice());

            let overlay = wad.lump(Lump::Overlay).unwrap().unwrap();
            let tables = MenuTables::read(&overlay, &reference, revision).unwrap();
            let id = i32::from(tables.items[2].description);
            let raw = &messages[find_index(&messages, id).unwrap()].text;
            assert!(raw.starts_with(b"With the \x0cHeli-Pack\x08 upgrade"));
            if revision == BootRevision::Us101 {
                assert_eq!(id, 0x2dd8);
                assert_eq!(canonical(id), b"exit \x12");
            }
        }
    }
}
