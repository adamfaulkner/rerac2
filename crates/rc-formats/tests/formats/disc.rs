//! `disc` on the disc files (`SCUS_972.68` v1.01 and v2.00): the table of contents, the front-end blob, the GUI
//! sprites and the boot ELF's tables, against the values read in Ghidra (docs/plan/bringup.md §5). Skipped
//! without the data folder (`extracted/`, or `RC_EXTRACTED`).

use rc_formats::disc::boot::{BootElf, BootRevision};
use rc_formats::disc::front_end::FrontEnd;
use rc_formats::disc::gui_sprite::{self, Prim};
use rc_formats::disc::toc::{movie_row, Toc, MISC_FRONT_END};

fn read(rel: &str) -> Option<Vec<u8>> { std::fs::read(rc_formats::test_data::root().join(rel)).ok() }

#[test]
fn front_end_and_main_menu() {
    let Some(hdr) = read("RC2.HDR") else { eprintln!("skipped: no RC2.HDR in the data folder"); return };
    let elf = read("SCUS_972.68").unwrap();
    let boot = BootElf::parse(&elf).unwrap();
    let toc = Toc::parse(&hdr).unwrap();
    let part = toc.misc_part(MISC_FRONT_END).unwrap();
    let expected = match boot.revision {
        BootRevision::Us101 => (1281, 1110),
        BootRevision::Us200 => (1283, 1109),
    };
    assert_eq!((part.sector, part.sectors), expected);
    let misc = read("G/MISC.WAD").unwrap();
    let fe = FrontEnd::parse(rc_formats::wad::decompress(&misc[part.bytes()]).unwrap()).unwrap();
    for i in 0..3 {
        let s = fe.splash(i).unwrap();
        assert_eq!((s.width, s.height, s.rgba.len()), (512, 416, 512 * 416 * 4), "splash {i}");
    }
    assert_eq!(fe.backdrop().unwrap().width, 512);
    let tex = fe.textures().unwrap();
    assert_eq!(tex.iter().map(|t| (t.width, t.height)).collect::<Vec<_>>(), [(32, 32), (256, 128), (256, 128)]);
    let mut en = fe.strings(0).unwrap();
    en.normalize_front_end_ids(boot.revision);
    assert_eq!(en.get(0x2c35), b"New Game");
    assert_eq!(en.get(0x2c2b), b"Load");
    assert_eq!(en.get(0x2bec), b"Options");
    assert_eq!(en.get(0x2db6), b"Press START");

    let (rows, options) = boot.front_menus().unwrap();
    assert_eq!(rows.iter().map(|r| (r.text, r.kind)).collect::<Vec<_>>(), [(0x2c35, 4), (0x2c2b, 5), (0x2bec, 3)]);
    assert!(options.iter().any(|r| r.text == 0x307a && r.target == 0x2597c8));
    let g = boot.glyphs(boot.revision.glyph_tables()[0]).unwrap();
    assert_eq!((g[b'A' as usize].u, g[b'A' as usize].v, g[b'A' as usize].advance), (0, 0, 14));
    assert_eq!((g[b'0' as usize].v, g[b'0' as usize].advance), (0x40, 13));
}

#[test]
fn gui_sprites_and_movies() {
    let Some(hdr) = read("RC2.HDR") else { eprintln!("skipped: no RC2.HDR in the data folder"); return };
    let toc = Toc::parse(&hdr).unwrap();
    let block = toc.gui_block().unwrap();
    let elf = read("SCUS_972.68").unwrap();
    let revision = BootElf::parse(&elf).unwrap().revision;
    let sector = match revision {
        BootRevision::Us101 => 16416,
        BootRevision::Us200 => 16415,
    };
    assert_eq!((block.sector, block.sectors), (sector, 64));
    let hud = read("G/HUD.WAD").unwrap();
    let sprites = gui_sprite::parse(&hud[block.bytes()]).unwrap();
    assert_eq!(sprites.len(), 230);
    let (fill, frame) = (&sprites[&0x73], &sprites[&0x74]);
    assert_eq!((fill.vertices.len(), fill.frames.len(), fill.frames[0].len()), (6, 2, 2));
    assert_eq!(frame.vertices.len(), 28);
    assert_eq!(fill.prims, [Prim::Texture(0xff), Prim::Quad([0, 1, 2, 3]), Prim::Quad([3, 2, 4, 5])]);
    // Bone 1 slides along x between the two keys (the button's width).
    assert_eq!((fill.frames[0][1].translation[0], fill.frames[1][1].translation[0]), (3654.0, 23762.0));
    assert_eq!(fill.frames[0][1].parent, Some(0));

    let m = toc.movie(movie_row(0xb2).unwrap()).unwrap().unwrap();
    assert_eq!(m.bytes, 22_675_460);
    // The title's couch movies: rows 34..=40, all present.
    for id in 0xb3..=0xb9 { assert!(toc.movie(movie_row(id).unwrap()).unwrap().is_some(), "movie {id:#x}"); }
}

/// The save format against the disc: the boot ELF's chunk tables, the save blob (`MISC.WAD` part 2) and its blank
/// save, whose header sizes equal the tables' (else every save would load as "out of date").
#[test]
fn save_blob_and_template() {
    use rc_formats::disc::save_game::{card_dir_name, ChunkTables, SaveBlob, SaveFile, LEVEL_SLOTS};
    let Some(hdr) = read("RC2.HDR") else { eprintln!("skipped: no RC2.HDR in the data folder"); return };
    let toc = Toc::parse(&hdr).unwrap();
    let elf = read("SCUS_972.68").unwrap();
    let tables = ChunkTables::from_boot_elf(&BootElf::parse(&elf).unwrap()).unwrap();
    let part = toc.misc_part(2).unwrap();
    let misc = read("G/MISC.WAD").unwrap();
    let blob = SaveBlob::parse(&misc[part.bytes()], tables.file_size()).unwrap();
    let save = SaveFile::parse(&blob.template, tables.global_size()).unwrap();
    println!(
        "tables: {} global chunks ({:#x} bytes), {} level chunks ({:#x}); file {:#x}; static.ico {:#x}; template crcs ok {}",
        tables.global.len(), tables.global_size(), tables.level.len(), tables.level_size(), tables.file_size(),
        blob.static_ico.len(), save.all_crcs_ok()
    );
    assert_eq!(u32::from_le_bytes(blob.template[0..4].try_into().unwrap()) as usize, tables.global_size());
    assert_eq!(u32::from_le_bytes(blob.template[4..8].try_into().unwrap()) as usize, tables.level_size());
    assert_eq!(save.levels.len(), LEVEL_SLOTS);
    assert_eq!(save.global.chunks.iter().map(|c| c.id).collect::<Vec<_>>(), tables.global.iter().map(|d| d.id).collect::<Vec<_>>());
    assert_eq!(save.to_bytes(tables.global_size()), blob.template, "the template re-encodes byte for byte");
    let cnf = read("SYSTEM.CNF").unwrap();
    assert_eq!(card_dir_name(&cnf).unwrap(), "BASCUS-97268RATCHET");
}

/// The pause tables of a level found from Aranos's addresses: the same Weapons grid on Oozla, the Lancer's record.
#[test]
fn menu_tables_relocate_across_levels() {
    use rc_formats::disc::level::{LevelWad, Lump};
    use rc_formats::disc::menu_tables::MenuTables;
    let overlay = |i: u32| -> Option<Vec<u8>> {
        let f = read(&format!("G/LEVEL{i}.WAD"))?;
        Some(LevelWad::parse(&f).ok()?.lump(Lump::Overlay).ok()??.to_vec())
    };
    let (Some(a), Some(o)) = (overlay(0), overlay(1)) else { eprintln!("skipped: no disc data"); return };
    let elf = read("SCUS_972.68").unwrap();
    let revision = BootElf::parse(&elf).unwrap().revision;
    let (m0, m1) = (MenuTables::read(&a, &a, revision).unwrap(), MenuTables::read(&o, &a, revision).unwrap());
    use rc_formats::disc::menu_tables::Grid;
    let items = |m: &MenuTables, g| m.grid(g).iter().map(|c| c.item).collect::<Vec<_>>();
    assert_eq!(items(&m0, Grid::Weapons).len(), 24);
    assert_eq!(items(&m0, Grid::Hand), [0xd, 0x24, 0x27, 0, 0x2e, 0x37]);
    assert_eq!(items(&m0, Grid::Packs), [2, 3]);
    assert_eq!(items(&m0, Grid::Boots), [0x14, 0x13, 0x36]);
    assert_eq!(items(&m0, Grid::ItemsMain), [0x15, 7, 0x32, 5, 0x26, 0x33, 4, 8]);
    assert_eq!(m0.grid(Grid::ItemsCounters)[3], rc_formats::disc::menu_tables::GridCell { icon: 0xeaa2, frame: 3, kind: 2, item: 0 });
    for g in Grid::ALL {
        assert_eq!(m0.grid(g), m1.grid(g), "{g:?}");
    }
    assert_eq!(m0.walk(Grid::Hand), [0xd, 0x24, 0x27, 0, 0x2e, 0x37, 0, 0]);
    assert_eq!(m0.walk(Grid::Weapons).len(), 24);
    let lancer = m0.items[0x1e];
    assert_eq!((lancer.icon, lancer.max_ammo, lancer.uses_ammo), (0xea64, 200, true));
    assert_eq!(m1.items[0x1e], lancer);
}

#[test]
fn item_pictures_decode() {
    let (Some(hdr), Some(hud), Some(bonus)) =
        (read("RC2.HDR"), read("G/HUD.WAD"), read("G/BONUS.WAD"))
    else { eprintln!("skipped: no disc data"); return };
    let toc = Toc::parse(&hdr).unwrap();
    let (mut pause, mut galaxy, mut specials) = (0, 0, 0);
    use rc_formats::disc::toc::PictureTable;
    for (t, i) in PictureTable::ALL.into_iter().flat_map(|t| (0..t.rows()).map(move |i| (t, i))) {
        let Some(part) = toc.item_picture(t, i).unwrap() else { continue };
        let r = part.bytes();
        let file = if t.file() == "G/BONUS.WAD" { &bonus } else { &hud };
        let p = rc_formats::disc::item_picture::parse(&file[r.start..r.end.min(file.len())])
            .unwrap_or_else(|e| panic!("{t:?} picture {i}: {e}"));
        if let Ok(dir) = std::env::var("RC_DUMP_DIR") {
            std::fs::write(format!("{dir}/item_picture_{t:?}_{i}_{}x{}.rgba", p.width, p.height), &p.rgba).unwrap();
        }
        if t == PictureTable::Galaxy { galaxy += 1; }
        else if t.file() == "G/BONUS.WAD" { specials += 1; }
        else { pause += 1; }
    }
    assert_eq!(pause, 74 + 16 + 42 + 11 + 10);
    assert_eq!(galaxy, 27);
    assert_eq!(specials, 30 + 5 + 33);
}

#[test]
fn zz_print_texts() {
    let Ok(ids) = std::env::var("RC_TEXT_IDS") else { return };
    let (Some(hdr), Some(misc)) = (read("RC2.HDR"), read("G/MISC.WAD")) else { return };
    let part = Toc::parse(&hdr).unwrap().misc_part(MISC_FRONT_END).unwrap();
    let en = FrontEnd::parse(rc_formats::wad::decompress(&misc[part.bytes()]).unwrap()).unwrap().strings(0).unwrap();
    for id in ids.split(',') { let i = u32::from_str_radix(id, 16).unwrap(); eprintln!("{i:#x}: {:?}", String::from_utf8_lossy(en.get(i))); }
}

/// Aranos's ties: every vertex of every LOD gets its colour from its class's colour program (none left black, none
/// reading past the class's slots), and every instance has its colour slots.
#[test]
fn tie_colour_programs() {
    use rc_formats::disc::level::{LevelWad, Lump, Part};
    use rc_formats::tie::{BLACK, SELF_LIT};
    let Some(file) = read("G/LEVEL0.WAD") else { return };
    let w = LevelWad::parse(&file).unwrap();
    let gp = rc_formats::wad::decompress(w.part_bytes(Part::Gameplay).unwrap().unwrap()).unwrap();
    let core_data = rc_formats::wad::decompress(w.lump(Lump::CoreData).unwrap().unwrap()).unwrap();
    let core = rc_formats::level::parse_level_core(w.lump(Lump::CoreIndex).unwrap().unwrap(), core_data.len()).unwrap();
    let classes = rc_formats::tie::parse_level_ties(&core, &core_data).unwrap();
    let (mut all, mut self_lit) = (0, 0);
    for c in &classes {
        for v in c.class.lods.iter().flatten().flat_map(|p| &p.vertices) {
            all += 1;
            assert_ne!(v.colors, [BLACK; 4], "class {}", c.o_class);
            assert!(v.colors.iter().all(|&s| s == SELF_LIT || s < c.class.colours.slots), "class {}: {:?}", c.o_class, v.colors);
            if v.colors.contains(&SELF_LIT) { self_lit += 1; }
        }
    }
    assert_eq!((all, self_lit), (93418, 3298));
    let insts = rc_formats::disc::gameplay::tie_instances(&gp).unwrap();
    let cols = rc_formats::disc::gameplay::tie_colours(&gp, insts.len()).unwrap();
    assert!(cols.iter().all(Option::is_some));
    assert_eq!(cols[0].as_ref().map(|c| (c.bias, c.shift, c.slots.len())), Some(([0x18, 0x18, 0x18], 3, 92)));
}

#[test]
fn height_maps() {
    use rc_formats::disc::level::{LevelWad, Lump};
    let mut seen = Vec::new();
    for level in 0..30 {
        let Some(file) = read(&format!("G/LEVEL{level}.WAD")) else { continue };
        let w = LevelWad::parse(&file).unwrap();
        let core_data = rc_formats::wad::decompress(w.lump(Lump::CoreData).unwrap().unwrap()).unwrap();
        let core = rc_formats::level::parse_level_core(w.lump(Lump::CoreIndex).unwrap().unwrap(), core_data.len()).unwrap();
        let Some(m) = rc_formats::height_map::parse_height_map(&core, &core_data).unwrap() else { continue };
        assert!(m.cell[0] > 0.0 && m.cell[1] > 0.0 && m.step > 0.0);
        seen.push(level);
    }
    // The three levels that place the weather (class 0x0578).
    if !seen.is_empty() { assert_eq!(seen, [1, 15, 19]); }
}

/// Maktar's two chunks (the resort, the arena) parse as tfrags and collision; chunk 0 is the core's own world.
#[test]
fn maktar_chunks() {
    use rc_formats::disc::level::{LevelWad, Lump};
    let Some(file) = read("G/LEVEL2.WAD") else { eprintln!("skipped: no disc data"); return };
    let w = LevelWad::parse(&file).unwrap();
    let core_data = rc_formats::wad::decompress(w.lump(Lump::CoreData).unwrap().unwrap()).unwrap();
    let core = rc_formats::level::parse_level_core(w.lump(Lump::CoreIndex).unwrap().unwrap(), core_data.len()).unwrap();
    let core_tfrags = rc_formats::tfrag::parse_level_tfrags(&core, &core_data).unwrap();
    let c0 = w.chunk(0).unwrap().expect("chunk 0");
    let c1 = w.chunk(1).unwrap().expect("chunk 1");
    eprintln!("core {} tfrags; chunk 0 {} tfrags {} cells; chunk 1 {} tfrags {} cells", core_tfrags.len(), c0.tfrags.len(), c0.collision.cells.len(), c1.tfrags.len(), c1.collision.cells.len());
    assert_eq!(c0.tfrags.len(), core_tfrags.len());
    assert!(!c1.tfrags.is_empty());
    assert!(w.chunk(2).unwrap().is_none());
}


#[test]
fn local_map_lumps_and_authored_placement() {
    use rc_formats::disc::{level::{LevelWad, Lump}, level_map::{self, MapFile, MASK_BYTES}};
    let Some(header) = read("RC2.HDR") else { eprintln!("skipped: no disc data"); return };
    let toc = Toc::parse(&header).unwrap();
    let hud = read("G/HUD.WAD").unwrap();
    let aranos = read("G/LEVEL0.WAD").unwrap();
    let overlay = LevelWad::parse(&aranos).unwrap().lump(Lump::Overlay).unwrap().unwrap();
    let revision = BootElf::parse(&read("SCUS_972.68").unwrap()).unwrap().revision;
    let placement = level_map::placements(overlay, revision).unwrap();
    let empty = [5, 10, 15, 21, 27];
    for level in 0..28 {
        let pair = [false, true].map(|alt| toc.planet_picture(level, alt).unwrap());
        assert_eq!(pair[0].is_none(), empty.contains(&level), "level {level}");
        assert_eq!(pair[0].is_some(), pair[1].is_some(), "level {level}");
        let [Some(regular), Some(alternate)] = pair else { continue };
        let [map, alt] = [regular, alternate].map(|p| MapFile::parse(&hud[p.bytes()]).unwrap_or_else(|e| panic!("level {level}: {e}")));
        assert_eq!(map.zones, alt.zones, "level {level}");
        assert_eq!(map.runs(), alt.runs(), "level {level}");
        if level == 1 {
            let p = placement[level][0];
            let point = p.pixel([277.5, 640.6]);
            assert!((point[0] - 125.0).abs() < 0.01 && (point[1] - 27.0).abs() < 0.01);
            let p = map.picture(&[0; MASK_BYTES], None);
            assert_ne!(p.rgba, map.picture(&[255; MASK_BYTES], None).rgba);
        }
    }
    let late = placement[20];
    assert_ne!(late[0].pixel([400.0, 230.0]), late[1].pixel([400.0, 230.0]));
}
