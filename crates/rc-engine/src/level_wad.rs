//! A Going Commando level for the shared renderers: `G/LEVELn.WAD`'s lumps (rc_formats::disc::level) read into the
//! same [`LoadedLevel`] R&C1's levels fill (crate::level_load), so tfrags, ties, shrubs, the sky, the occlusion grid,
//! the collision and the textures draw through R&C1's renderers (docs/plan/bringup.md §6).
//!
//! What a Going Commando level has so far (§6.3): A, the world; C, the moby classes at their instances (R&C1's moby
//! reader with R&C2's vertex table header, `rc_formats::moby::parse_moby_class_for`). Left empty here, each for its
//! milestone: the tie / shrub / tfrag / moby lighting (D: neutral colours), the HUD, the level code's water tables,
//! the sound (E).

use crate::level_load::{LoadTimings, LoadedLevel};
use anyhow::{Context, Result};
use rc_formats::disc::{gadget, toc::Toc};
use rc_formats::disc::level::{LevelWad, LevelWadReader, Lump, Part};
use rc_formats::disc::menu_tables::MenuTables;
use rc_formats::{level, texture, tfrag};
use std::path::Path;
use std::time::Instant;

/// Level `index`'s file in the data folder.
pub fn file_name(index: u32) -> String { format!("G/LEVEL{index}.WAD") }

/// Ratchet's body (rc_formats::disc::armor): level class 0's header and skeleton with armour `armor`'s packets, its
/// textures appended to the level's moby texture table (slot `k` of the armour = entry `moby_textures.len() + k`).
/// The wrench (class 0x47) is supplied the same way from its row ([`rc_formats::disc::armor::WRENCH_ROW`]).
fn attach_ratchet(root: &Path, core: &level::LevelCore, mobys: &mut crate::moby_render::LevelMobys, textures: &mut Vec<texture::LevelTexture>, armor: usize) -> Result<()> {
    attach_armour_row(root, core, mobys, textures, 0, armor)
}

/// Armour row `row` of `G/ARMOR.WAD` (`RC2.HDR`'s table): its mesh and textures (crate::armour_dress re-dresses with
/// it).
pub(crate) fn read_armour(root: &Path, row: usize) -> Result<rc_formats::disc::armor::Armor> {
    use rc_formats::disc::{armor as ar, toc::Toc};
    let hdr = crate::disc_source::read(root, "RC2.HDR")?;
    let parts = ar::armors(&Toc::parse(&hdr)?)?;
    let part = *parts.get(row).with_context(|| format!("no armour row {row}"))?;
    Ok(ar::read(&crate::disc_source::read(root, "G/ARMOR.WAD")?, part)?)
}

/// Armour row `row`'s mesh and textures into class `o_class` ([`attach_ratchet`]; the level starts in row 0, the body
/// the game asks for is put on by crate::armour_dress).
fn attach_armour_row(root: &Path, core: &level::LevelCore, mobys: &mut crate::moby_render::LevelMobys, textures: &mut Vec<texture::LevelTexture>, o_class: i32, row: usize) -> Result<()> {
    let a = read_armour(root, row)?;
    let class = mobys.classes.iter_mut().find(|c| c.o_class == o_class).with_context(|| format!("no class {o_class} in the level"))?;
    rc_formats::moby::attach_packets(&mut class.class, &a.mesh)?;
    let base = core.moby_textures.len().max(textures.iter().filter(|t| t.table == texture::TextureTable::Moby).map(|t| t.index + 1).max().unwrap_or(0));
    for (k, t) in a.textures.into_iter().enumerate() {
        let index = base + k;
        let slot = u8::try_from(index).context("moby texture index past 255")?;
        if let Some(e) = class.entry.textures.get_mut(k) { *e = slot; }
        textures.push(texture::LevelTexture { table: texture::TextureTable::Moby, index, source: texture::TextureSource::Entry(bytemuck_zeroed()), texture: t });
    }
    Ok(())
}

/// The hand gadgets the port loads with every level (`G/GADGET.WAD`, rc_formats::disc::gadget): the game streams the
/// one in Ratchet's hand (`0x306018`) when he takes it; the port has them from the start.
pub const GADGETS: [i32; 8] = [
    rc_game::hero::items::LANCER_CLASS as i32,
    rc_game::hero::items::GRAVITY_BOMB_CLASS as i32,
    rc_game::hero::items::DYNAMO_CLASS as i32,
    rc_game::hero::items::TRACTOR_CLASS as i32,
    rc_game::hero::items::ELECTROLYZER_CLASS as i32,
    rc_game::hero::items::SPIDERBOT_CLASS as i32,
    rc_game::hero::items::SWINGSHOT_CLASS as i32,
    rc_game::moby::classes::thermanator::HAND_CLASS as i32,
];

/// The hand classes loaded with level `index` from `G/GADGET.WAD`: [`GADGETS`] and those of every weapon the vendors
/// sell (`rc_game::vendor::STOCK_LEVELS` and the Gadgetron vendor's `GADGETRON_ITEMS`, the item records' `+0x04`), and
/// their upgrades' rows' classes: the game loads one as the vendor previews it (`0x306258`) or the upgrade screen
/// swaps to it; the port has them from the start.
///
/// Only the classes the gadget header lists: `0x306018` streams a class only when it finds it in the header
/// (`0x150080`, 0x30 entries) and otherwise does nothing, the class being the level's own. The weapons it does not
/// list (the Zodiac 0xec8, the Clank Zapper 0xed8 and its upgrade 0x259, the Lava Gun's 0xcb2, …) are in every
/// level's core class table (checked on levels 0..26), so they load with the level's mobys.
fn gadget_classes(tables: &MenuTables) -> Vec<i32> {
    let mut out: Vec<i32> = GADGETS.to_vec();
    // Every weapon a vendor sells, on every level: one bought on a later planet is carried back to the earlier ones,
    // and on into the levels past the vendors' last (the game streams a weapon's class into its gadget slots when it is
    // equipped; the port keeps them all loaded).
    // The weapons no vendor sells but the port holds (the Sheepinator, item 0x10, got from the game's own reward)
    // stream in the same way when equipped.
    let sold = rc_game::vendor::STOCK_LEVELS.iter().map(|&(item, _)| item).chain(rc_game::vendor::GADGETRON_ITEMS).chain([rc_game::hero::items::SHEEPINATOR]);
    for item in sold {
        let Some(c) = tables.items.get(item as usize).map(|r| r.classes[0]).filter(|&c| c != 0) else { continue };
        if !out.contains(&c) { out.push(c); }
    }
    // The upgrades' hand classes of those items (rc_game::upgrades: the records' `+0x3a` chain from each base row; the
    // game streams the new class at the upgrade screen's swap, `0x3805e0`).
    for item in 0..0x38usize {
        let Some(base) = tables.items.get(item).filter(|r| out.contains(&r.classes[0])) else { continue };
        let mut next = base.next;
        for _ in 0..8 {
            let Some(r) = usize::try_from(next).ok().filter(|&n| n != 0).and_then(|n| tables.items.get(n)) else { break };
            if r.classes[0] != 0 && !out.contains(&r.classes[0]) { out.push(r.classes[0]); }
            next = r.next;
        }
    }
    out
}

/// The level's selected gadgets share one read of their archive.
struct GadgetWad {
    bytes: Vec<u8>,
    entries: Vec<gadget::GadgetEntry>,
}

impl GadgetWad {
    fn load(root: &Path, tables: &MenuTables) -> Result<Self> {
        let hdr = crate::disc_source::read(root, "RC2.HDR")?;
        let entries = gadget::gadgets(&Toc::parse(&hdr)?)?;
        let entries = gadget_classes(tables).into_iter().filter_map(|class| {
            entries.iter().find(|e| e.o_class == class).copied()
        }).collect();
        let bytes = crate::disc_source::read(root, "G/GADGET.WAD")?;
        Ok(Self { bytes, entries })
    }
}

/// Gadget `o_class` (part A of its `GADGET.WAD` entry): its class and sequences added to the level's moby classes, its
/// textures appended to the moby texture table (slot `k` = entry `moby_textures.len() + k`, as the armour's), reached
/// through the class's texture base (`LevelMobyClass::texture_base`): the game keeps them in its gadget slots, so
/// they may go past the 255 a byte slot holds on a level whose table is nearly full (Endako).
fn attach_gadget(wad: &[u8], entry: &gadget::GadgetEntry, core: &level::LevelCore, mobys: &mut crate::moby_render::LevelMobys, textures: &mut Vec<texture::LevelTexture>) -> Result<()> {
    let o_class = entry.o_class;
    let gadget::Gadget { class: blob, textures: tex } = gadget::read(wad, entry)?;
    let class = rc_formats::moby::parse_moby_class(&blob).with_context(|| format!("gadget {o_class:#x}: class"))?;
    let seqs = rc_formats::moby_anim::parse_sequences(&blob, &class).with_context(|| format!("gadget {o_class:#x}: sequences"))?;
    let base = core.moby_textures.len().max(textures.iter().filter(|t| t.table == texture::TextureTable::Moby).map(|t| t.index + 1).max().unwrap_or(0));
    let mut slots = [0xffu8; 16];
    for (k, t) in tex.into_iter().enumerate() {
        let index = base + k;
        slots[k] = k as u8;
        textures.push(texture::LevelTexture { table: texture::TextureTable::Moby, index, source: texture::TextureSource::Entry(bytemuck_zeroed()), texture: t });
    }
    mobys.anim.push(std::sync::Arc::new(rc_formats::moby_anim::MobyAnimClass::new(&class, seqs)));
    mobys.classes.push(rc_formats::moby::LevelMobyClass { o_class, entry: level::ClassEntry { offset_in_asset_wad: 0, o_class, unknown_8: 0, unknown_c: 0, textures: slots }, class, texture_base: base });
    Ok(())
}

/// The ship's hull class blob (rc_formats::disc::space; `0x1a7af8 & 3`, 0 on a new game).
fn ship_hull_blob(root: &Path, hull: usize) -> Result<Vec<u8>> {
    use rc_formats::disc::{space, toc::Toc};
    let hdr = crate::disc_source::read(root, "RC2.HDR")?;
    crate::disc_source::read_space_part(root, space::hull_part(&Toc::parse(&hdr)?, hull)?)
}

/// The ship's hull ([`ship_hull_blob`]) as class 0x0d54: the level load (`0x304660`) appends it under that id, so the
/// ship's mobys draw it (with its metal packets) and not the core's 0x0d54. The core entry stays (its `+8` takes
/// the paint, [`attach_ship_paint`]).
fn attach_ship_hull(mobys: &mut crate::moby_render::LevelMobys, blob: &[u8]) -> Result<()> {
    use rc_formats::disc::space::HULL_CLASS;
    let class = rc_formats::moby::parse_moby_class(blob).context("ship hull: class")?;
    let seqs = rc_formats::moby_anim::parse_sequences(blob, &class).context("ship hull: sequences")?;
    match mobys.classes.iter().position(|c| c.o_class == HULL_CLASS) {
        Some(i) => {
            mobys.anim[i] = std::sync::Arc::new(rc_formats::moby_anim::MobyAnimClass::new(&class, seqs));
            mobys.classes[i].class = class;
        }
        None => {
            // A level whose core has no 0x0d54 (Oozla): the load appends it all the same (`0x304c14`), so the parked
            // ship (rc_game::travel) and the ship scenes' actors have a class; its texture slots are all 0xff and its
            // entry takes the paint (`+8 ≠ 0`).
            mobys.anim.push(std::sync::Arc::new(rc_formats::moby_anim::MobyAnimClass::new(&class, seqs)));
            mobys.classes.push(rc_formats::moby::LevelMobyClass { o_class: HULL_CLASS, entry: level::ClassEntry { offset_in_asset_wad: 0, o_class: HULL_CLASS, unknown_8: 1, unknown_c: 0, textures: [0xff; 16] }, class, texture_base: 0 });
        }
    }
    Ok(())
}

/// The ship's paint (rc_formats::disc::space; `0x1a7af8 >> 16 & 0x1f`, 0 on a new game) appended to the level's moby
/// texture table and given to every slot of the classes whose core entry has `+8 ≠ 0` (`0x304660`: the ship and its
/// parts).
fn attach_ship_paint(root: &Path, core: &level::LevelCore, mobys: &mut crate::moby_render::LevelMobys, textures: &mut Vec<texture::LevelTexture>, paint: usize) -> Result<()> {
    use rc_formats::disc::{space, toc::Toc};
    let hdr = crate::disc_source::read(root, "RC2.HDR")?;
    let bytes = crate::disc_source::read_space_part(root, space::paint_part(&Toc::parse(&hdr)?, paint)?)?;
    let t = space::decode_paint(&bytes)?;
    let index = core.moby_textures.len().max(textures.iter().filter(|t| t.table == texture::TextureTable::Moby).map(|t| t.index + 1).max().unwrap_or(0));
    // The appended paint can sit beyond the byte-sized slots in the level's original table.
    for class in mobys.classes.iter_mut().filter(|c| c.entry.unknown_8 != 0) {
        class.texture_base = index;
        class.entry.textures = [0; 16];
    }
    textures.push(texture::LevelTexture { table: texture::TextureTable::Moby, index, source: texture::TextureSource::Entry(bytemuck_zeroed()), texture: t });
    Ok(())
}

/// An empty texture-table entry (the armour's textures have no entry in the level's table).
fn bytemuck_zeroed() -> rc_formats::level::TextureEntry { rc_formats::level::TextureEntry { data_offset: 0, width: 0, height: 0, ty: 0, palette: 0, mipmap: 0, pad: 0 } }

/// The class bytes for gameplay collision, reactions and joint lists.
#[derive(Default)]
pub struct ClassBlobs {
    pub collision: Vec<(i32, rc_formats::moby_collision::MobyCollision)>,
    pub blobs: std::collections::HashMap<i32, Vec<u8>>,
}

pub(crate) fn open_level(root: &Path, index: u32) -> Result<LevelWadReader> {
    let path = root.join(file_name(index));
    let file = std::fs::File::open(&path).with_context(|| format!("opening {}", path.display()))?;
    LevelWadReader::new(file).with_context(|| format!("reading {}", path.display()))
}

/// Level `index`'s code overlay (the data lump 0: Insomniac's sectioned executable, [`overlay_read`]).
pub fn overlay(root: &Path, index: u32) -> Result<Vec<u8>> {
    open_level(root, index)?.lump(Lump::Overlay)?.context("no overlay")
}

pub fn class_blobs(root: &Path, index: u32, tables: &MenuTables) -> Result<ClassBlobs> {
    let mut wad = open_level(root, index)?;
    let core_index = wad.lump(Lump::CoreIndex)?.context("no core index")?;
    let core_data = rc_formats::wad::decompress(&wad.lump(Lump::CoreData)?.context("no core data")?)?;
    let core = level::parse_level_core(&core_index, core_data.len())?;
    let gadgets = GadgetWad::load(root, tables).ok();
    parse_class_blobs(&core, &core_data, gadgets.as_ref(), ship_hull_blob(root, 0).ok())
}

fn parse_class_blobs(core: &level::LevelCore, core_data: &[u8], gadgets: Option<&GadgetWad>, hull: Option<Vec<u8>>) -> Result<ClassBlobs> {
    let mut collision = rc_formats::moby_collision::parse_level(core, core_data)?;
    let mut blobs: std::collections::HashMap<i32, Vec<u8>> = core
        .moby_classes
        .iter()
        .filter_map(|e| core.block(core_data, &format!("moby_class/{:04}", e.o_class)).map(|b| (e.o_class, b.to_vec())))
        .collect();
    if let Some(gadgets) = gadgets {
        for entry in &gadgets.entries {
            if let Ok(blob) = gadget::read_class(&gadgets.bytes, entry) { blobs.insert(entry.o_class, blob); }
        }
    }
    // The ship's mobys use the hull's class (attach_ship_hull), its collision and joint lists included.
    if let Some(b) = hull {
        let hull = rc_formats::disc::space::HULL_CLASS;
        collision.retain(|(c, _)| *c != hull);
        match rc_formats::moby_collision::MobyCollision::of_class(&b) {
            Ok(Some(c)) => collision.push((hull, c)),
            Ok(None) => {}
            Err(e) => eprintln!("level: the ship hull's collision not parsed ({e})"),
        }
        blobs.insert(hull, b);
    }
    Ok(ClassBlobs { collision, blobs })
}

/// The level's HUD textures (`0x2ff200`): the header is lump 3, its five banks lumps 4..8 (WAD-compressed; the
/// absent ones 16-byte stubs); R&C1's HUD format (rc_formats::hud).
pub fn hud(root: &Path, index: u32) -> Result<rc_formats::hud::Hud> {
    let mut wad = open_level(root, index)?;
    hud_from_lumps(|l| Ok(wad.lump(l)?))
}

fn hud_from_lumps<B: AsRef<[u8]>>(mut lump: impl FnMut(Lump) -> Result<Option<B>>) -> Result<rc_formats::hud::Hud> {
    let header = lump(Lump::Lump3)?.context("no HUD header")?;
    let mut bank = |l: Lump| -> Vec<u8> {
        let Some(bytes) = lump(l).ok().flatten() else { return Vec::new() };
        let bytes = bytes.as_ref();
        if bytes.len() <= 16 { return Vec::new(); }
        if rc_formats::wad::is_wad(bytes) { rc_formats::wad::decompress(bytes).unwrap_or_default() } else { bytes.to_vec() }
    };
    let banks = [bank(Lump::HudHeader), bank(Lump::HudBank0), bank(Lump::HudBank1), bank(Lump::HudBank2), bank(Lump::HudBank3)];
    Ok(rc_formats::hud::parse_hud(header.as_ref(), [&banks[0], &banks[1], &banks[2], &banks[3], &banks[4]])?)
}

/// Level `index`'s chunk `k` world (rc_formats::disc::level::LevelWad::chunk): its tfrags, lit as the load lights
/// the core's (`0x36b4f0`), and its collision. `None` for a chunk the level does not have.
pub fn chunk_world(root: &Path, index: u32, k: usize) -> Result<Option<(Vec<tfrag::Tfrag>, rc_formats::collision::Collision)>> {
    let name = file_name(index);
    let file = crate::disc_source::read(root, &name)?;
    let wad = LevelWad::parse(&file).with_context(|| name.clone())?;
    let Some(chunk) = wad.chunk(k).with_context(|| format!("{name}: chunk {k}"))? else { return Ok(None) };
    let gameplay = rc_formats::wad::decompress(wad.part_bytes(Part::Gameplay)?.context("no gameplay part")?).context("decompressing the gameplay file")?;
    let mut tfrags = chunk.tfrags;
    if let Some(l) = crate::moby_light::load(root, &gameplay).context("loading the light bank")? {
        for t in &mut tfrags { t.rgba = rc_formats::tfrag_light::light_tfrag(t, &l.bank, &l.table); }
    }
    Ok(Some((tfrags, chunk.collision)))
}

pub fn load(root: &Path, index: u32) -> Result<LoadedLevel> {
    let mut t = LoadTimings::default();
    let start = Instant::now();
    let name = file_name(index);
    let file = crate::disc_source::read(root, &name)?;
    let wad = LevelWad::parse(&file).with_context(|| name.clone())?;
    let lump = |l: Lump| -> Result<&[u8]> { wad.lump(l)?.with_context(|| format!("{name}: no {l:?} lump")) };
    let core_index = lump(Lump::CoreIndex)?;
    let gs_ram = lump(Lump::GsRam)?;
    t.read = start.elapsed();

    let t0 = Instant::now();
    let core_data = rc_formats::wad::decompress(lump(Lump::CoreData)?).context("decompressing the core data")?;
    let gameplay = rc_formats::wad::decompress(wad.part_bytes(Part::Gameplay)?.context("no gameplay part")?).context("decompressing the gameplay file")?;
    t.decompress = t0.elapsed();

    let t0 = Instant::now();
    let core = level::parse_level_core(core_index, core_data.len()).context("parsing the core index")?;
    t.parse_core = t0.elapsed();

    let t0 = Instant::now();
    // The level's lights and the normal table (the tfrag, tie and moby light passes).
    let lights = crate::moby_light::load(root, &gameplay).context("loading the light bank")?;
    // Lit as the level loader lights them (`0x36b4f0` over every tfrag); `RC_NO_LIGHT=1` keeps the stored colours.
    let mut tfrags = tfrag::parse_level_tfrags(&core, &core_data).context("parsing tfrags")?;
    if let Some(l) = &lights {
        for t in &mut tfrags { t.rgba = rc_formats::tfrag_light::light_tfrag(t, &l.bank, &l.table); }
    }
    t.parse_tfrags = t0.elapsed();
    let t0 = Instant::now();
    let textures = texture::parse_textures(&core, &core_data, gs_ram).context("decoding textures")?;
    t.parse_textures = t0.elapsed();
    let t0 = Instant::now();
    let tfrag_lod = crate::tfrag_lod::load(&core, &core_data, gs_ram)?;

    // Level settings: the background colour (+0x00) and the fog (+0x0c..+0x20) are where R&C1 keeps them (Aranos:
    // background (0x96, 0xbe, 0xd2), fog colour (0x66, 0x66, 0x81), near 61440, far 358400).
    let fog = crate::game_camera::LevelFog::parse(&gameplay).context("parsing level settings")?;
    let background = crate::game_camera::level_background(&gameplay).context("parsing level settings")?;
    let background = crate::sky_render::flat_background(index).unwrap_or(background);
    let collision = rc_formats::collision::parse_collision(&core, &core_data)
        .map_err(|e| eprintln!("level {index}: collision not parsed ({e})"))
        .ok();
    let ties = crate::tie_render::load_ties(index, &core, &core_data, gs_ram, &gameplay, &textures, lights.as_ref()).context("loading ties")?;
    let shrubs = crate::shrub_render::load_shrubs(&core, &core_data, gs_ram, &gameplay, &textures, lights.as_ref()).context("loading shrubs")?;
    // The shells turn by the game's own rotations (rc_game::sky).
    let sky = crate::sky_render::load(&core, &core_data, index).context("loading the sky")?;
    let mut textures = textures;
    // Terrain, ties and shrubs already own their mip chains, including any copied fallback bases.
    textures.retain(|t| t.table == texture::TextureTable::Moby);
    let mut mobys = crate::moby_render::load_mobys_with_gs(root, &core, &core_data, &gameplay, gs_ram, collision.as_ref()).context("loading mobys")?;
    if let Err(e) = attach_ratchet(root, &core, &mut mobys, &mut textures, 0) { eprintln!("level: Ratchet's armour not attached ({e:#}); he has no mesh"); }
    if let Err(e) = attach_armour_row(root, &core, &mut mobys, &mut textures, 0x47, rc_formats::disc::armor::WRENCH_ROW) { eprintln!("level: the wrench's mesh not attached ({e:#})"); }
    let play = std::env::var("RC_PLAY").as_deref() != Ok("0");
    let revision = crate::disc_source::boot_revision();
    let read_overlays = || -> Result<(&[u8], Option<Vec<u8>>)> {
        let target = lump(Lump::Overlay)?;
        let reference = if index == 0 { None } else { Some(overlay(root, 0)?) };
        Ok((target, reference))
    };
    let (menu_tables, effects) = match read_overlays() {
        Ok((target, reference)) => {
            let reference = reference.as_deref().unwrap_or(target);
            let menus = MenuTables::read(target, reference, revision)
                .map_err(|e| eprintln!("play: no pause tables ({e:#})")).unwrap_or_default();
            let effects = if play && collision.is_some() {
                crate::level_code::LevelEffects::read(target, reference, index, revision)
                    .map_err(|e| eprintln!("play: the level's effect tables not read ({e:#})")).unwrap_or_default()
            } else {
                Default::default()
            };
            (menus, effects)
        }
        Err(e) => {
            eprintln!("play: no overlay tables ({e:#})");
            Default::default()
        }
    };
    let gadgets = GadgetWad::load(root, &menu_tables).map_err(|e| eprintln!("level: gadgets not loaded ({e:#})")).ok();
    if let Some(gadgets) = &gadgets {
        for entry in &gadgets.entries {
            if let Err(e) = attach_gadget(&gadgets.bytes, entry, &core, &mut mobys, &mut textures) {
                eprintln!("level: gadget {:#x} not loaded ({e:#})", entry.o_class);
            }
        }
    }
    let hull = ship_hull_blob(root, 0).and_then(|blob| {
        attach_ship_hull(&mut mobys, &blob)?;
        Ok(blob)
    }).map_err(|e| eprintln!("level: the ship's hull not attached ({e:#})")).ok();
    if let Err(e) = attach_ship_paint(root, &core, &mut mobys, &mut textures, 0) { eprintln!("level: the ship's paint not attached ({e:#})"); }
    let class_blobs = (play && collision.is_some()).then(|| parse_class_blobs(&core, &core_data, gadgets.as_ref(), hull)
        .unwrap_or_else(|e| {
            eprintln!("play: no class blobs ({e:#}): no moby collision");
            ClassBlobs::default()
        }));
    let occlusion = crate::occlusion::load(&core, &core_data, &gameplay, &tfrags, &ties.instances, &mobys.instances).context("loading occlusion")?;
    let particles = crate::particle_render::LevelParticles {
        textures: rc_formats::particle_tex::parse_particle_textures(&core, core_index, &core_data).map_err(|e| eprintln!("level: no particle textures ({e})")).ok(),
    };
    let height_map = rc_formats::height_map::parse_height_map(&core, &core_data).map_err(|e| eprintln!("level: no height map ({e})")).ok().flatten();
    let hud = play.then(|| hud_from_lumps(|l| Ok(wad.lump(l)?))
            .map_err(|e| eprintln!("play: no HUD icons ({e:#})")).ok())
        .flatten();
    let death_z = rc_formats::disc::gameplay::level_settings(&gameplay)?
        .and_then(|s| s.get(0x28..0x2c))
        .map_or(f32::NEG_INFINITY, |b| f32::from_le_bytes(b.try_into().unwrap()));
    t.finish_world = t0.elapsed();
    println!(
        "level {index} ({name}): {} tfrags, {} textures, {} tie classes / {} instances, {} shrub classes / {} instances, {} moby classes / {} instances, sky {}, collision {}",
        tfrags.len(), textures.len(), ties.classes.len(), ties.instances.len(), shrubs.classes.len(), shrubs.instances.len(),
        mobys.classes.len(), mobys.instances.len(),
        sky.is_some(), collision.is_some()
    );
    let t0 = Instant::now();
    let audio = audio(root, index, &wad, core_index, &core, &core_data, &gameplay, collision.clone(), gadgets.as_ref());
    t.audio = t0.elapsed();
    t.total = start.elapsed();
    Ok(LoadedLevel {
        tfrags, textures, fog, background, mobys, ties, shrubs, sky, occlusion, tfrag_lod, particles,
        audio, collision, death_z, height_map, gameplay, menu_tables, class_blobs, hud, effects, timings: t,
    })
}

/// The level's music (`G/AUDIOn.WAD`): its header (`s32 size, 0`, then `{sector, bytes}` from +8; in memory at
/// `0x150838`, L02) lists mono VAG streams, an empty entry 0 bytes; track t is stream t with stream t + 1 as its right
/// channel (rc_game::audio::music::MusicTrack::table: `rc2_l00_main_al` / `_ar`, then the body `_bl` / `_br` at
/// t + 2). The table goes on with the scenes' and the announcer's speech; the first
/// [`rc_game::audio::music::TRACKS`] entries are loaded.
fn music(root: &Path, index: u32) -> Result<Vec<Option<std::sync::Arc<rc_game::audio::music::MusicTrack>>>> {
    use rc_game::audio::music::{MusicTrack, TRACKS};
    use std::io::{Read, Seek, SeekFrom};

    let path = root.join(format!("G/AUDIO{index}.WAD"));
    let mut file = std::fs::File::open(&path).with_context(|| format!("opening {}", path.display()))?;
    let file_size = file.metadata()?.len();
    let mut header = [0; 8];
    file.read_exact(&mut header).context("AUDIO header")?;
    let word = |bytes: &[u8]| u32::from_le_bytes(bytes.try_into().unwrap()) as u64;
    let size = word(&header[..4]).min(file_size);
    let entries = ((size.saturating_sub(8) / 8) as usize).min(TRACKS);
    let mut table = vec![0; entries * 8];
    file.read_exact(&mut table).context("AUDIO stream table")?;

    // The source level still renders during the flight. Reuse one stream
    // buffer so the destination's entire archive never sits beside its tracks.
    let mut buffer = Vec::new();
    let mut streams = Vec::with_capacity(entries);
    for (k, entry) in table.chunks_exact(8).enumerate() {
        let at = word(&entry[..4]) * 2048;
        let bytes = word(&entry[4..]);
        if bytes == 0 {
            streams.push(None);
            continue;
        }
        anyhow::ensure!(at + bytes <= file_size, "AUDIO stream {k} past the end");
        buffer.resize(bytes as usize, 0);
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut buffer).with_context(|| format!("reading AUDIO stream {k}"))?;
        let track = MusicTrack::from_vag(&buffer)
            .map_err(|e| eprintln!("audio: music stream {k} not read ({e})")).ok();
        streams.push(track);
    }
    Ok(MusicTrack::table(&streams))
}

/// The hand gadgets' sounds (`0x306018` / `0x305d50`): a gadget's part B is a sound bank of its own (bank 4) and its
/// class's defs (blob header +0x0d count, +0x28 pointer) play from it, their `index` the blob's own (the loader only
/// writes the bank handle). The port's audio has one bank, so each gadget's is appended to the level's and its defs
/// point past the level's sounds.
fn gadget_sounds(gadgets: &GadgetWad, bank: &mut rc_formats::sound_bank::Bank, sounds: &mut rc_formats::sound_bank::LevelSounds) {
    let run = |bank: &mut rc_formats::sound_bank::Bank, sounds: &mut rc_formats::sound_bank::LevelSounds| -> Result<()> {
        for entry in &gadgets.entries {
            let o = entry.o_class;
            let Some(own) = gadget::sound_bank(&gadgets.bytes, entry)? else { continue };
            let blob = gadget::read_class(&gadgets.bytes, entry)?;
            let b = rc_formats::buf::Buf(&blob);
            let (n, ptr) = (b.u8(0x0d)? as usize, b.i32(0x28)?);
            let mut defs: Vec<rc_formats::sound_bank::SoundDef> = if n > 0 && 0 < ptr { b.pod_slice(ptr as usize, n, "gadget sound defs")? } else { Vec::new() };
            let base = bank.append(&own);
            for d in &mut defs {
                // 0xffff: no sound (the remap's "none").
                if d.index != 0xffff { d.index = base + d.index; }
                d.bank_handle = 4;
            }
            let bank_ids = defs.iter().map(|d| d.index).collect();
            let c = rc_formats::sound_bank::ClassSounds { o_class: o, bank_ids, defs, header_count: Some(n as u8) };
            match sounds.classes.iter_mut().find(|c| c.o_class == o) {
                Some(x) => *x = c,
                None => sounds.classes.push(c),
            }
        }
        Ok(())
    };
    if let Err(e) = run(bank, sounds) { eprintln!("audio: the gadgets' sounds not read ({e:#})"); }
}

/// The chunk banks (rc_formats::disc::level::Part::ChunkBank0..2, bank handles 1..3; rc_game::audio::chunk): each
/// appended once to the level's bank (989snd here plays from one), and chunk 0's loaded as the level start loads it
/// (`0x304420` stage 4 → `0x32e4a0(0)`); the chunk switch loads another (rc_game::audio::AudioSystem::chunk_switch).
fn chunk_sounds(wad: &LevelWad, bank: &mut rc_formats::sound_bank::Bank, sounds: &mut rc_formats::sound_bank::LevelSounds) -> rc_game::audio::chunk::ChunkBanks {
    let read = |p: Part| -> Result<Option<rc_formats::sound_bank::Bank>> {
        let Some(part) = wad.part_bytes(p)? else { return Ok(None) };
        let raw = if rc_formats::wad::is_wad(part) { rc_formats::wad::decompress(part)? } else { part.to_vec() };
        Ok(Some(rc_formats::sound_bank::parse_bank(&raw)?))
    };
    let mut base = [None; 3];
    for (k, p) in [Part::ChunkBank0, Part::ChunkBank1, Part::ChunkBank2].into_iter().enumerate() {
        match read(p) {
            Ok(b) => base[k] = b.map(|b| bank.append(&b)),
            Err(e) => eprintln!("audio: chunk {k}'s sound bank not read ({e:#})"),
        }
    }
    let mut banks = rc_game::audio::chunk::ChunkBanks::new(sounds, base);
    banks.load(sounds, 0);
    banks
}

/// The level's sound data for crate::audio_out (rc_game::audio, the 989snd bank R&C1's reader parses as it is): the
/// level's core sound bank (the file's part 1), the sound definitions (level and class, `0x304660`'s remap) and the
/// music ([`music`]) and the sound instances. Not yet: the env sample points. None with `RC_AUDIO=0` or when the
/// bank does not read (with a warning).
fn audio(root: &Path, index: u32, wad: &LevelWad, core_index: &[u8], core: &level::LevelCore, core_data: &[u8], gameplay: &[u8], collision: Option<rc_formats::collision::Collision>, gadgets: Option<&GadgetWad>) -> Option<rc_game::audio::LevelAudio> {
    if !crate::audio_out::enabled() { return None; }
    let run = || -> Result<rc_game::audio::LevelAudio> {
        let part = wad.part_bytes(Part::CoreBank)?.context("no core sound bank part")?;
        let bank = if rc_formats::wad::is_wad(part) { rc_formats::wad::decompress(part)? } else { part.to_vec() };
        let mut bank = rc_formats::sound_bank::parse_bank(&bank)?;
        let mut sounds = rc_formats::sound_bank::parse_level_sounds(core_index, core, core_data)?;
        if let Some(gadgets) = gadgets { gadget_sounds(gadgets, &mut bank, &mut sounds); }
        let chunk_banks = chunk_sounds(wad, &mut bank, &mut sounds);
        let bank = std::sync::Arc::new(bank);
        let music = music(root, index).unwrap_or_else(|e| {
            eprintln!("audio: the level's music not read ({e:#})");
            Default::default()
        });
        // The sound instances (the gameplay's `sound_instances` section, R&C1's records) with their pvar blocks (in
        // the moby pvar table: `{def, min, max, timer, slot}`, the reverb boxes' `{type, depth}`).
        let instances = match rc_formats::disc::gameplay::section(gameplay, "sound_instances")? {
            Some(sec) => rc_formats::sound_bank::parse_sound_instances_at(sec, 0)?,
            None => Vec::new(),
        };
        let pvars = rc_formats::disc::gameplay::pvar_blocks(gameplay)?;
        let instance_pvars = instances.iter().map(|i| usize::try_from(i.pvar_index).ok().and_then(|k| pvars.get(k)).cloned()).collect();
        Ok(rc_game::audio::LevelAudio {
            bank, sounds, instances, instance_pvars, music, env_points: Vec::new(), collision: collision.map(std::sync::Arc::new), chunk_banks,
            level_split: crate::mobys::footstep_base(gameplay),
        })
    };
    match run() {
        Ok(a) => {
            // The music streams up to the first gap (the level's own tracks; the speech follows).
            let names: Vec<&str> = a.music.iter().map_while(Option::as_ref).map(|m| m.name.as_str()).collect();
            println!("audio: {} sounds, {} samples, {} level defs, {} classes with sounds, {} sound instances, chunk banks at {:?}, music {:?} ({} streams)", a.bank.sounds.len(), a.bank.vags.len(), format!("{} (split at {})", a.sounds.level_defs.len(), a.level_split), a.sounds.classes.iter().filter(|c| !c.defs.is_empty()).count(), a.instances.len(), a.chunk_banks.base, names, a.music.iter().flatten().count());
            Some(a)
        }
        Err(e) => {
            eprintln!("audio: the level's sound data not read ({e:#}); no audio");
            None
        }
    }
}

/// `(vaddr, bytes)` from a level overlay (`overlay.bin`, Insomniac's "ratchet executable": `[dest, size, type,
/// entry]` + data per section until the entry changes; docs/formats/wad_layouts_rac1.md §4).
pub fn overlay_read(overlay: &[u8], vaddr: u32, len: usize) -> Option<Vec<u8>> {
    let word = |o: usize| overlay.get(o..o + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let (mut pos, mut entry) = (0usize, None);
    while pos + 16 <= overlay.len() {
        let (dest, size, ty, ep) = (word(pos)?, word(pos + 4)? as usize, word(pos + 8)?, word(pos + 12)?);
        if *entry.get_or_insert(ep) != ep { break; }
        let data = overlay.get(pos + 16..pos + 16 + size)?;
        if ty == 1 && vaddr >= dest && (vaddr - dest) as usize + len <= size {
            let o = (vaddr - dest) as usize;
            return Some(data[o..o + len].to_vec());
        }
        pos += 16 + size;
    }
    None
}
