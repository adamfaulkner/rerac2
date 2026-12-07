//! The game-wide state the level code reads and writes (L00 / the boot's .bss; names from the addresses' readers):
//! currency, health limits and the per-level tallies. What a save holds is milestone I (docs/plan/bringup.md).

/// The player's progress fields the gameplay code touches.
#[derive(Clone, Debug)]
pub struct GameState {
    /// `0x1a7a00`: bolts (u32; `CollectBolts`' add path).
    pub bolts: u32,
    /// `0x1a7a04`: raritanium.
    pub raritanium: u32,
    /// `0x1a7a08`: the health limit (the heal clamp and the HUD's bar).
    pub max_health: i32,
    /// `0x1a79f8`: the level (planet) index.
    pub level: i32,
    /// `0x1b19d0` (L02 `0x1b3150`): the occlusion's mode (`0x2e54a0`): 0 everything visible, 2 the grid
    /// (`0x2e4d88`), else the mask kept. The level's object loader (`0x3012a0`, L02 `0x305380`) sets 2 when the level
    /// has a grid and occlusion mappings, else 0 (rc-engine's level start); Aranos's arrival sets 0 after its scene
    /// and 2 once its fly-by is over (`0x3846d0`).
    pub occlusion: i32,
    /// `0x1b2794`: the frame a crate last played its break sound.
    pub crate_sound_frame: i32,
    /// `$gp+0x3a6c`: the frame an ammo pickup last played its sound (crate::moby::classes::pickup).
    pub pickup_sound_frame: i32,
    /// The level sound table's defs below its split asked this tick without a moby (`0x360750(i, 0, 0)`, L02
    /// `0x367f58`: the GUI's set — the pause, the quick select, the ship's pages, the health's rise), played at the
    /// listener by the engine at the tick's end (crate::audio::level_sounds).
    pub level_sounds: Vec<i32>,
    /// `0x1a7a1c`: the bolt bank: value a drop could not put into bolt mobys (the limit per drop, bolts that fell
    /// far from the camera); each later drop takes (bank + 49) / 50 of it.
    pub bolt_bank: i32,
    /// `0x1a7a18` / `0x1a7a14`: the XP bank and the XP total.
    pub xp_bank: i32,
    pub xp: i32,
    /// The per-level save bytes of the uids (`0x19b4a8 + level·0x400`, 3 bits per uid: low nibble even uids, high
    /// odd): how often a crate was broken (the bolt percentage table's row) and bit 3 (the second table).
    pub uid_bits: Vec<u8>,
    /// This tick's HUD requests: `0x30d910(n)` (the bolt counter shows for n ticks) and `0x30d9f8(n)` (the health).
    pub show_bolts: Option<i32>,
    pub show_health: Option<i32>,
    /// The random stream (`0x1163b0`).
    pub rng: crate::rng::Rng,
    /// Recent crate breaks (`$gp+0x3fc`, decays): fewer bolt mobys a drop the more.
    pub recent_breaks: i32,
    /// `$gp+0x3f8` / the frame counter `0x1b1948` of the last break.
    pub last_break_frame: i32,
    pub frame: i32,
    /// `0x1a7bc8`: the play time in frames (`0x3596d0`: one a game frame; the save slots show it as hh:mm).
    pub play_time: i32,
    /// `0x1a7bf0`: per level, visited (the level start sets 1; the save page's load starts a new game from a save of
    /// level 0 not visited yet).
    pub visited: Vec<u8>,
    /// `0x13a148 + 4·level`: the deaths on each level (`0x2b31f0` counts one; the space missions' second help 0xa18
    /// at the first, fifth and tenth, crate::moby::classes::space::mission).
    pub deaths: Vec<u32>,
    /// The Electrolyzer's puzzle: its screen's draw, the light set it writes, the view's tangent it holds
    /// (crate::moby::classes::electrolyzer).
    pub puzzle: crate::moby::classes::electrolyzer::PuzzleState,
    /// The Hacker's puzzle: its board, the mode's view, the screen's white and draws (crate::hacker).
    pub hacker: crate::hacker::HackerState,
    /// `0x1a7b02`: Clank rides on Ratchet's back (not yet on Aranos's opening); `0x1a7a11`: the Thruster-Pack (else the
    /// Heli-Pack).
    pub clank: bool,
    pub thruster: bool,
    /// `0x1a7b36` with the item `0x1a739c` = 0x36: the Charge Boots on.
    pub charge_boots: bool,
    /// `0x1a7b14`: the Grind Boots.
    pub grind_boots: bool,
    /// `0x1a7a30..0x1a7a3a`: the platinum bolts' nanotech upgrades (+1 health each); `0x18c350` / `0x18c34c`: the
    /// XP of the health level reached and of the next.
    pub nanotech: [bool; 10],
    pub level_xp: [i32; 2],
    /// The boss health bar (`0x2f20b8(fraction, …)`: `$gp−0x5f2c` the fraction, `$gp−0x5f28` 5 ticks left, refreshed each
    /// tick of a fight; the bar's draw `0x2f2158`: crate::hud::boss_bar).
    pub boss_bar: Option<(f32, i32)>,
    /// `$gp−0x5f24`: the bar's boss picture (`0x2f20b8`'s second argument, 1 + its frame of icon 0xeaa7; 0 none).
    pub boss_icon: i32,
    /// The orbit fights' ticks fought (L22 / L23 `$gp+0x2a8`, the level's own word: kept over the deaths, fresh on
    /// the level's entry; crate::moby::classes::level22::boss cuts its opponent's health by it).
    pub orbit_ticks: i32,
    /// The side meter (`0x2fc520`, crate::hud::SideMeter): the Sheepinator's drain.
    pub side_meter: crate::hud::SideMeter,
    /// The casters' shadow directions, Ratchet's shadow pitch and the level's key lights (crate::shadow_volumes).
    pub shadow: crate::shadow_volumes::ShadowState,
    /// `0x1b1a68`: the death height (the level's setting; objects change it).
    pub death_z: Option<f32>,
    /// The ocean's water (crate::water::ocean; L01 `$gp+0xdec` / `$gp+0xde8`, L09 `0x1b30a4` / `0x1b30a0`, L06
    /// `0x1b3284` / `0x1b3280`): the level of the water and the height it waves to (what Oozla's floating objects
    /// read, `0x3bc3b8`; 0 until the class runs).
    pub water_base: f32,
    pub water_z: f32,
    /// The ocean's two surface layers' texture scroll (s, t), within ±1 (L01 `0x1b2fd0`, L09 `0x1b3090`, L06
    /// `0x1b3270`).
    pub water_scroll: [[f32; 2]; 2],
    /// The camera where the ocean's last update saw it (L01 `$gp+0x3fd0`, L09 `$gp+0x4090`, L06 `0x1b3260`).
    pub water_cam: [f32; 3],
    /// `0x19b2e8 + level·0x10`: the missions' progress, two bits per sub-mission (`mission + level·0x10`, bits
    /// `2·(sub & 3)`); `0x18c0e6`: the mission whose area Ratchet is in.
    pub missions: Vec<u8>,
    pub mission_area: u8,
    /// The camera-tweak requests (`0x1bb970`).
    pub cam_tweaks: crate::camera::CamTweaks,
    /// The camera shakes (`0x1b8d60`).
    pub shakes: crate::camera::Shakes,
    /// Per uid: `0x21d554` what happened since the checkpoint (the mission + 2), `0x21e1c4` gone for good (a respawn
    /// leaves it out); `0x1b1c60` the missions' table (bit 7: running); `0x1c5400` / `0x1c54c0` the missions' banked XP
    /// and bolts (mission·3 + sub).
    pub uid_pending: Vec<u8>,
    pub uid_dead: Vec<u8>,
    pub mission_table: Vec<u8>,
    pub mission_xp: Vec<i32>,
    pub mission_bolts: Vec<i32>,
    /// The checkpoint (`0x21dd70` position, `0x21dd80` angles), from the spawn points.
    pub checkpoint: Option<([f32; 3], [f32; 3])>,
    /// `0x21ddc0`: the level's uid bits as the checkpoint kept them (a respawn puts them back).
    pub checkpoint_bits: Vec<u8>,
    /// The checkpoint record's chunk (`0x21eb20 + 0xc68`, written by the save `0x359b20`): the restore (`0x359d58`)
    /// switches back to it when another is in place. Its music word (`+0xc64`) is not kept.
    pub checkpoint_chunk: i32,
    /// The spawn point that showed the checkpoint message last (`$gp + 0x400`).
    pub last_checkpoint: Option<usize>,
    /// The message boxes' requests this tick (crate::msgbox).
    pub messages: Vec<crate::msgbox::Request>,
    /// The help panel (`0x27d7c8` its state, 0 none; `0x27d7ec` / `0x27d7f0` the text asked for and its slot) and
    /// the slots' counts (`0x18c958 + 0xc·slot`: the times △ dismissed it; −1 off; the space fights' up to 0x92).
    pub help_state: i32,
    pub help_req: Option<(i32, i32)>,
    pub help_counts: Vec<i16>,
    /// The help panel's shift up or down (L25 `0x28e888`, Aranos's `0x27d808`) and the frames it is kept for
    /// (`0x28e88c`): asked every tick by whoever wants it ([`GameState::help_offset`]), gone when not asked again.
    pub help_shift: i32,
    pub help_shift_ticks: i32,
    /// The help slots' other words (`0x18c958 + 0xc·slot`: `+2` a spare short the hints use as a timer, `+4` the
    /// play time it was last shown, `+8` the levels it was shown on, bit 31 once shown at all).
    pub help_aux: Vec<i16>,
    pub help_last: Vec<i32>,
    pub help_levels: Vec<u32>,
    /// The help requests waiting their turn (`0x1b2248`: up to 7, each text once; [`GameState::help_later`]).
    pub help_queue: Vec<(i32, i32)>,
    /// The panel asked to close (L03 `0x2f61e8`, [`GameState::help_cancel`]): taken by the panel's next tick
    /// (crate::help::Panel::tick, which owns the state's ticks and the slot shown, `0x2820a0`): the slot it must be
    /// showing, or −1 any.
    pub help_close: Option<i32>,
    /// Oozla's hint manager's save bytes (crate::moby::classes::oozla::update_0c23): `0x13962d` (bit 2: the missions'
    /// hint given), `0x139633` (bit 1: past the strafing hint's zone), `0x139653` (the cliff's top reached); Maktar's
    /// (crate::moby::classes::maktar_hints): `[0]` bit 4 (the same byte `0x13962d`), `[3]` `0x13962e` (a bit per
    /// level: the arena's hint given), `[4]` `0x139634` (the strafing zone reached).
    /// Kept for the session only, as the help slots are.
    pub hint_flags: [u8; 5],
    /// `0x18c310`: Ratchet in one of the tutorial's no-item areas.
    pub no_item_area: bool,
    /// `0x1c92c0`: the level's variant (the scenes and the level code set it; 0 on a load). On a level in chunks it is
    /// the chunk in place (L01 `0x1c9a40`, L02 `0x1caa80`): [`GameState::switch_chunk`].
    pub variant: i32,
    /// A chunk switch asked for this tick ([`GameState::switch_chunk`]), which the engine does after it.
    pub chunk_request: Option<i32>,
    /// `0x1a7b00`: the items had (one byte each); `0x139948`: the planets in the order they were unlocked (the list
    /// `0x322730` keeps: 28 slots, 0 free; the ship's galaxy map lists them so, crate::travel).
    pub items: Vec<u8>,
    pub quick_select: Vec<i32>,
    /// `0x1a7bd0`: the planets unlocked (one byte per level, `0x322730`).
    pub planets: Vec<u8>,
    /// The ship and the planet travel (crate::travel).
    pub travel: crate::travel::Travel,
    /// `0x1a73b8`: the quick select's eight slots (their items, 0 empty; crate::quick_select).
    pub ring: [i32; 8],
    /// `0x139688 + 4·item`: the ammo (items whose row has ammo, crate::hero::items::ItemRow).
    pub ammo: Vec<i32>,
    /// `0x1a7398`: the last weapon held (the hand item ○ brings back), `0x1a7a10`: the wrench was out.
    pub held: i32,
    pub wrench_out: bool,
    /// `$gp+0x1574`: the shot trails' texture phase (crate::moby::classes::shot::draw_trail).
    pub trail_phase: f32,
    /// `0x2e5df8`'s view distance (units; 1024 from the level load, 1024..4096): the projection's far plane (`0x1bd2e4`
    /// = it × 1024) and the mobys' draw cap (`0x1b1e34` = it − 64). The mountains 0x0c4c ask for 3000.
    pub view_far: f32,
    /// The sky's turning shells (crate::sky).
    pub sky: crate::sky::SkySpin,
    /// `0x1bb000` (count `0x1bb120`): the latest tick's screen markers (crate::hud::marker), drawn by the HUD.
    pub markers: Vec<crate::hud::Marker>,
    /// `0x139768`: the scenes seen (one bit each).
    pub scenes_seen: Vec<bool>,
    /// The scene queue, the modes and the scene playing (crate::scene).
    pub scenes: crate::scene::Scenes,
    /// The level camera system (crate::cameras).
    pub cameras: crate::cameras::Cameras,
    /// `0x220d50`: the ship's parts (`0x360d28`).
    pub ship_parts: Vec<usize>,
    /// `0x1b9000`: the camera under water (crate::fog).
    pub underwater: bool,
    /// `0x1b1900..`: the level fog globals (crate::fog), the level settings' at the level start.
    pub fog: crate::fog::FogGlobals,
    /// The explosions' fog flash (L02 `0x427ab8` / `0x427b30`; crate::fog::FogFlash).
    pub fog_flash: crate::fog::FogFlash,
    /// The trigger areas' occupants (`0x1b1a7c`, filled by `0x2ae140` for the areas asked about in the last 10
    /// frames, the area record's `+0x3a`): only Ratchet is kept (the helpers 0xcb / 0xeb0 and the decoys are not on
    /// Aranos).
    pub area_ask: Vec<i16>,
    pub area_hero: Vec<bool>,
    /// `0x2f50f8`'s request: the level to go to (`0x1b1940`; −1 the front end), the level's main loop ending
    /// (`$gp − 0x611c`).
    pub next_level: Option<i32>,
    /// The request's `save`: the autosave `0x30d658(0, level)` before the level ends.
    pub next_level_save: bool,
    /// `0x1a7a04`: the space fights' bolt pickups (the first one's help asked).
    pub bolt_help_done: bool,
    /// `0x1a7a04` itself and its panel's ticks left (`0x40f3e0`, the ship's `+0x30`).
    pub space_bolts: i32,
    pub space_bolts_shown: i32,
    /// Oozla's path riders 0x061c (crate::moby::classes::oozla::update_061c): the hits they took this level (L01
    /// `gp+0x834`, cleared by each one's set-up; the fourth gives skill point 0xd).
    pub rider_hits: i32,
    /// Oozla's breakables left (L01 `$gp−0x400`: each one's set-up adds one, its break takes one; 0x12dc sets 66 on
    /// the level's second frame; none left gives skill point 0xf).
    pub store_left: i32,
    /// The level's path points the path networks opened (`w` 0 in the path data `0x1fe700`), as (path, point):
    /// crate::path_network::open / points_now.
    pub path_openings: Vec<(i32, usize)>,
    /// L03 `$gp+0xec8`: the frame of the last blast of Endako's robots (crate::moby::classes::endako_d).
    pub robot_blast_frame: i32,
    /// L14 `$gp−0x240` and `0x237980` (L03 `0x1aef60` / `0x237f40`): the arcs' 16 random jitter vectors, drawn once a
    /// frame, and the frame they were drawn (crate::moby::classes::level14::arcs).
    pub arc_jitter: (i32, [[f32; 3]; 16]),
    /// `0x1a7a68`: the skill points, one byte each (crate::skill_points).
    pub skill_points: [u8; crate::skill_points::LEN],
    /// `0x1a7a48`: the cheats, one byte each (crate::cheats).
    pub cheats: [u8; crate::cheats::LEN],
    /// `0x1a7368` / `0x1a737c`: the hoverbike races' best times (ticks; 0 none), Barlow's five then Joba's
    /// (crate::moby::classes::race::bike).
    pub race_times: [i32; 10],
    /// `0x1a7b70`: the vendor's stock (crate::vendor: 32 slots, 0xff free, the item | 0x40 when owned as it went
    /// in); `0x1a7a12`: the challenge mode; `0x1a7a28`: the R&C1 save's weapons found (bits 0..4), for Barlow's
    /// Gadgetron vendor.
    pub stock: [u8; crate::vendor::STOCK_SLOTS],
    pub challenge: bool,
    pub rac1_weapons: u32,
    /// A vendor moby's request for game mode 5 (`0x32c5f0(5, 1, vendor)`, crate::moby::classes::vendor), taken by
    /// the engine after the moby tick; the vendors' globals `gp−0x100` (the glow phase) and `gp−0x108` / `gp−0x104`
    /// (the hologram's manipulator angles).
    pub vendor_open: Option<usize>,
    /// Game mode 5 asked for with no vendor moby (`0x332158(5, 1, 0, 0, 0)`: Maktar's arena menu's □): the list
    /// (0 the weapons); the engine opens it on a stand-in vendor before the camera (crate::vendor's virtual open).
    pub vendor_virtual: Option<i32>,
    pub vendor_phase: [f32; 3],
    /// The vendors' draw (`0x381568`): the beam's texture scroll `gp−0x110` and the rising glow's phase `gp−0x10c`.
    pub vendor_beam: [f32; 2],
    /// The action prompt's lease (crate::prompt).
    pub prompt: crate::prompt::Prompt,
    /// `0x1a7a20`: the armour worn (0 the Commando Suit, 1..4 Tetrafiber to Carbonox: the ARMOR.WAD row); `0x139645`:
    /// the armours this planet's vendor offers (bit = the level; the levels' code sets it, not ported); `0x1a7ac0` /
    /// `0x1a7a88`: per item, the weapon mods on offer (bit = the slot) and bought (bits 2·slot, 2·slot + 1);
    /// `0x139648`: the platinum bolts spent on mods; the platinum bolts found (`0x327c68`, at most 40: the engine
    /// reads them from the save's per-level bytes). crate::vendor.
    pub armor: i16,
    /// `0x1a7a22`: the crystals taken (Tabora's 0x08c4, crate::moby::classes::level08::crystal; the pause's items page
    /// shows it).
    pub crystals: u16,
    /// `0x1a7a24`: the moonstones (Grelbin's trader 0x1313 takes them, crate::moby::classes::level19::director).
    pub moonstones: i32,
    pub armor_offer: u8,
    pub mods_available: [u8; 0x38],
    pub mods_bought: [u8; 0x38],
    pub platinum_spent: u8,
    pub platinum_found: i32,
    /// `0x19b278 + 4·level + k`: platinum bolt k of the level found (crate::moby::classes::platinum).
    pub platinum: Vec<u8>,
    /// `0x1395b8..`: the game's flag bytes (the save keeps them; `0x139647` / `0x139648` are the slot machines' plays
    /// and [`Self::platinum_spent`]). Maktar's arena keeps its wins here (`0x1395b8 + 0x31..`, crate::moby::classes::arena).
    pub flags: Vec<u8>,
    /// Maktar's arena menu while it is up (crate::moby::classes::arena; the engine draws it).
    pub arena_menu: Option<crate::moby::classes::arena::Menu>,
    /// The arena's challenge HUD this tick (crate::moby::classes::arena::draw_hud).
    pub arena_hud: Option<crate::moby::classes::arena::ChallengeHud>,
    /// The arena's wipe this tick: the curtain's height (crate::moby::classes::arena::draw_wipe).
    pub arena_wipe: Option<i16>,
    /// The arena's win screen this tick (crate::moby::classes::arena::draw_results).
    pub arena_results: Option<crate::moby::classes::arena::Results>,
    /// `0x1a9010`: the arena master away from its desk state (set every tick it updates, cleared in state 1): on level
    /// 2 the lava kills with the electric death 0x7d (crate::hero::damage).
    pub arena_on: bool,
    /// `0x1aa1b0`: the arena challenge's drop index while one is fought (`0x3fb090(n)`; −1 none): a kill's bolts are
    /// then the arena's fixed count (crate::moby::bolts::drop).
    pub arena_drop: i32,
    /// `$gp+0x3ff0` / `+0x3ff4`: the screen's fades to black and to white (the frame's draw `0x2e9b68` covers the
    /// screen at `ftoi(fade × 128)` over everything, a fade past 1 held at 1; crate::gui::fill).
    pub fade_black: f32,
    pub fade_white: f32,
    /// `0x311b10`: the HUD's screen callback (crate::hud::ScreenCallback; the engine runs it in the HUD's draw).
    pub screen_callback: Option<crate::hud::ScreenCallback>,
    /// `0x31a090`: the class HUD callbacks (crate::hud::HudSlots; the engine runs them in the HUD's draw).
    pub hud_slots: crate::hud::HudSlots,
    /// The blocking fade under way ([`GameState::blocking_fade`]): the frame `k` of `n`.
    pub held_fade: Option<(u32, u32)>,
    /// The weapons' rows and experience (`0x139568`, `0x139868`) and the arena's kills (crate::upgrades).
    pub upgrades: crate::upgrades::Upgrades,
    /// The talk records (`0x139a28`, the save's chunk 15; crate::moby::talk::Record), kept with the game.
    pub talk_records: Vec<crate::moby::talk::Record>,
    /// The level's NPC busy word (L00 `0x1b1b68`, crate::moby::talk::busy): the HUD's update and draw wait while set.
    pub npc_busy: bool,
    /// The card save asked for this tick (`0x30d658(force, level)`, [`GameState::autosave`] / `save_forced`): force,
    /// and its level (−1 the current); the engine runs it with the card (crate::save::autosave).
    pub autosave_ask: Option<(bool, i32)>,
    /// Packed exploration masks, one per level, carried across level changes.
    pub map_masks: [Option<crate::level_map::SavedMask>; crate::level_map::LEVELS],
    /// The level's state log (L06 `0x21dc50`, L09 `0x21dd90`: the head of the checkpoint block; crate::save::LogEntry)
    /// and the checkpoint's copy of it (the block's copy, L09 `0x21ea00`).
    pub state_log: Vec<crate::save::LogEntry>,
    pub checkpoint_log: Vec<crate::save::LogEntry>,
    /// The pad's rumble channels and motors (`0x1b8b80`, crate::rumble): the weapons start and stop them.
    pub rumble: crate::rumble::Rumble,
}

/// The flag bytes `0x1395b8..0x139685` ([`GameState::flags`]): the save's global chunk 5 (0xcd bytes).
pub const FLAGS_LEN: usize = 0xcd;

/// `0x2621e0`: the health levels, the XP / 32 to the next (each gives one health), −1 ends.
const HP_LEVELS: [i16; 67] = [
    0, 180, 210, 240, 270, 300, 330, 360, 390, 420, 450, 480, 500, 520, 520, 520, 520, 520, 520, 520, 520, 520, 530, 530, 560,
    580, 600, 620, 640, 660, 680, 700, 720, 740, 760, 780, 800, 840, 810, 945, 1080, 1215, 1350, 1485, 1620, 1755, 1890, 2025,
    2160, 2250, 2340, 2340, 2340, 2340, 2340, 2340, 2340, 2340, 2340, 2385, 2475, 2520, 2610, 2700, 2790, 2880, 3000,
];

impl Default for GameState {
    fn default() -> Self {
        GameState {
            bolts: 0, raritanium: 0, max_health: 4, level: 0, occlusion: 0, crate_sound_frame: -100, pickup_sound_frame: -100, level_sounds: Vec::new(), bolt_bank: 0, xp_bank: 0, xp: 0, uid_bits: vec![0; 0x400],
            show_bolts: None, show_health: None, rng: Default::default(), recent_breaks: 0, last_break_frame: -1000, frame: 0,
            clank: false, thruster: false, charge_boots: false, grind_boots: false, nanotech: [false; 10], level_xp: [0; 2], death_z: None, boss_bar: None, boss_icon: 0, orbit_ticks: 0, side_meter: Default::default(), shadow: Default::default(), water_base: 0.0, water_z: 0.0, water_scroll: [[0.0; 2]; 2], water_cam: [0.0; 3], missions: vec![0; 0x200], mission_area: 0, cam_tweaks: Default::default(), shakes: Default::default(), uid_pending: vec![0; 0x800], uid_dead: vec![0; 0x800], mission_table: vec![0; 0x100],
            mission_xp: vec![0; 0x30], mission_bolts: vec![0; 0x30], checkpoint: None, checkpoint_bits: Vec::new(), checkpoint_chunk: 0, last_checkpoint: None, messages: Vec::new(), help_state: 0, help_req: None, help_counts: vec![0; 0x100], help_shift: 0, help_shift_ticks: 0, help_aux: vec![0; 0x100], help_last: vec![0; 0x100], help_levels: vec![0; 0x100], help_queue: Vec::new(), help_close: None, hint_flags: [0; 5], no_item_area: false, variant: 0, chunk_request: None, items: vec![0; 0x40], quick_select: vec![0; 28], planets: vec![0; 0x1c], travel: Default::default(), ring: [0; 8], ammo: vec![0; 0x50], held: 0, wrench_out: false, trail_phase: 0.0, view_far: 1024.0, sky: Default::default(), markers: Vec::new(), scenes_seen: vec![false; 0x100], scenes: Default::default(), cameras: Default::default(), ship_parts: Vec::new(), underwater: false, fog: Default::default(), fog_flash: Default::default(), area_ask: Vec::new(), area_hero: Vec::new(), next_level: None, next_level_save: false, bolt_help_done: false, space_bolts: 0, space_bolts_shown: 0, rider_hits: 0, store_left: 0, path_openings: Vec::new(), robot_blast_frame: 0, arc_jitter: (0, [[0.0; 3]; 16]), skill_points: [0; crate::skill_points::LEN], cheats: [0; crate::cheats::LEN], race_times: [0; 10], play_time: 0, visited: vec![0; 0x1c], deaths: vec![0; 0x1c], puzzle: Default::default(), hacker: Default::default(),
            stock: [0xff; crate::vendor::STOCK_SLOTS], challenge: false, rac1_weapons: 0, vendor_open: None, vendor_virtual: None, vendor_phase: [0.0; 3], vendor_beam: [0.0; 2], prompt: Default::default(),
            armor: 0, crystals: 0, moonstones: 0, armor_offer: 0, mods_available: [0; 0x38], mods_bought: [0; 0x38], platinum_spent: 0, platinum_found: 0, platinum: vec![0; 0x70], flags: vec![0; FLAGS_LEN], arena_menu: None, arena_hud: None, arena_wipe: None, arena_results: None, arena_on: false, arena_drop: -1, fade_black: 0.0, fade_white: 0.0, screen_callback: None, hud_slots: Default::default(), held_fade: None, upgrades: Default::default(),
            talk_records: vec![Default::default(); crate::moby::talk::RECORDS], npc_busy: false, autosave_ask: None, map_masks: Default::default(), state_log: Vec::new(), checkpoint_log: Vec::new(), rumble: Default::default(),
        }
    }
}

/// The items `0x2f45e0` puts in the quick select: those of the pause's Weapons and Gadgets lists (`0x28297e`,
/// `0x282706`) that the hand holds (record `−0x04` = 0; item 9's is 3) and that neither `0x286d4e` nor `0x1a8e60`
/// keeps off.
pub const RING_ITEMS: [i32; 28] = [
    0x1e, 0x2a, 0x16, 0x18, 0x17, 0x29, 0x1a, 0x2d, 0x1f, 0x1d, 0x25, 0x1b, 0x1c, 0x19, 0x20, 0x10, 0x12, 0x0c, 0x35, 0x0e, 0x11,
    0x2b, 0x2c, 0x0d, 0x24, 0x27, 0x2e, 0x37,
];

impl GameState {
    /// `0x2e5df8(far)`: the view distance, clamped to 1024..4096.
    pub fn set_view_far(&mut self, far: f32) { self.view_far = far.clamp(1024.0, 4096.0); }

    /// `0x1b1e34`: the mobys' draw-distance cap (the view distance − 64).
    pub fn moby_draw_cap(&self) -> i32 { self.view_far as i32 - 0x40 }

    /// `0x2f50f8(level, save)`: leave for `level` (−1: the front end, no save: the card's slot dropped); `save` asks
    /// for the autosave `0x30d658(0, level)` (the engine's, with the card).
    pub fn go_to_level(&mut self, level: i32, save: bool) {
        self.next_level = Some(level);
        self.next_level_save = save;
    }

    /// The level start (`0x2a3b88`, `0x304660`): level `level` with this level's state fresh and the game's kept (the
    /// bolts, the health and the XP, the items, the missions, the scenes seen, the help slots' counts). The per-level
    /// save bytes (`0x19b4a8 + level·0x400`) are one level's here: a level visited again starts as new.
    pub fn enter_level(&mut self, level: i32) {
        let old = std::mem::take(self);
        *self = GameState {
            level,
            bolts: old.bolts,
            raritanium: old.raritanium,
            max_health: old.max_health,
            bolt_bank: old.bolt_bank,
            xp_bank: old.xp_bank,
            xp: old.xp,
            rng: old.rng,
            clank: old.clank,
            thruster: old.thruster,
            charge_boots: old.charge_boots,
            grind_boots: old.grind_boots,
            nanotech: old.nanotech,
            level_xp: old.level_xp,
            missions: old.missions,
            help_counts: old.help_counts,
            items: old.items,
            quick_select: old.quick_select,
            planets: old.planets,
            // The ship mode's trip state goes with the game (`0x152c2c`: the landing on arrival).
            travel: crate::travel::Travel::carried(old.travel),
            ring: old.ring,
            ammo: old.ammo,
            held: old.held,
            wrench_out: old.wrench_out,
            scenes_seen: old.scenes_seen,
            play_time: old.play_time,
            visited: old.visited,
            map_masks: old.map_masks,
            deaths: old.deaths,
            stock: old.stock,
            challenge: old.challenge,
            rac1_weapons: old.rac1_weapons,
            armor: old.armor,
            crystals: old.crystals,
            moonstones: old.moonstones,
            mods_available: old.mods_available,
            mods_bought: old.mods_bought,
            platinum_spent: old.platinum_spent,
            platinum_found: old.platinum_found,
            platinum: old.platinum,
            skill_points: old.skill_points,
            cheats: old.cheats,
            race_times: old.race_times,
            upgrades: old.upgrades,
            // The save's flag bytes (chunk 5) and talk records (chunk 15) go with the game.
            flags: old.flags,
            talk_records: old.talk_records,
            ..Default::default()
        };
        // The level start (`0x2a3b88`): visited.
        if let Some(v) = usize::try_from(level).ok().and_then(|l| self.visited.get_mut(l)) {
            if *v == 0 { *v = 1; }
        }
        self.start_items();
        // `0x2fcf60`'s tail: the stock's slots no planet sells dropped (`0x2fceb8`); the planet's weapons come with
        // the level's item records (`0x2fd028`, crate::vendor::GameState::stock_for_level, the engine's load).
        self.stock_clean();
    }

    /// `0x2fcf60` (every level start, `0x2fcd40`): the items a game starts with, when not had yet — the Lancer (the
    /// weapon held, `0x1a7398`), the Gravity Bomb and the pilot's helmet (`0x1a73a0`; the head item is its default
    /// already). Not ported: the Weapons page's list `0x1a7b70`.
    pub fn start_items(&mut self) {
        use crate::hero::items::{GRAVITY_BOMB, LANCER};
        if self.items.get(LANCER as usize).is_some_and(|&b| b == 0) {
            self.get_item(LANCER);
            self.held = LANCER;
        }
        if self.items.get(GRAVITY_BOMB as usize).is_some_and(|&b| b == 0) { self.get_item(GRAVITY_BOMB); }
        if let Some(b) = self.items.get_mut(0x2f) { *b = 1; }
    }

    /// The Gravity Boots' owned-item byte at `0x1a7b13`, also read by magnetic movement.
    pub fn has_gravity_boots(&self) -> bool {
        self.items.get(crate::hero::items::GRAVITY_BOOTS as usize).is_some_and(|&owned| owned != 0)
    }

    /// `0x2f46e0(item)`: the item had, with its row's starting ammo when it has none, into the vendor's stock as
    /// owned (`0x2f47c0`, crate::vendor), and a slot of the quick select for it (`0x2f45e0`).
    pub fn get_item(&mut self, item: i32) {
        let r = crate::hero::items::row(self, item).copied();
        let Some(have) = self.items.get_mut(item.max(0) as usize) else { return };
        if *have != 0 { return; }
        *have = 1;
        // The item's current row (`0x139568`): its starting ammo.
        if let (Some(r), Some(a)) = (r, self.ammo.get_mut(item.max(0) as usize)) {
            if r.ammo && *a == 0 { *a = r.start_ammo; }
        }
        self.stock_add_raw(item);
        self.ring_add(item);
    }

    /// `0x2f45e0(item)`: an item of the pause's Weapons or Gadgets lists (`0x28297e`, `0x282706`) that the hand holds
    /// (its record's `−0x04` is 0) and that is not kept off the ring (`0x286d4e`, `0x1a8e60`) takes the first free
    /// slot, unless it has one: [`RING_ITEMS`].
    pub fn ring_add(&mut self, item: i32) {
        if !RING_ITEMS.contains(&item) || self.ring.contains(&item) { return; }
        if let Some(s) = self.ring.iter_mut().find(|s| **s == 0) { *s = item; }
    }

    /// `0x322730(planet)`: planet `planet` unlocked (`0x1a7bd0`); a planet of the galaxy map (below 0x15, or 0x18)
    /// goes after the ones unlocked before in the list `0x139948` (the map's order).
    pub fn unlock_planet(&mut self, planet: i32) {
        let Some(have) = self.planets.get_mut(planet.max(0) as usize) else { return };
        if *have != 0 { return; }
        *have = 1;
        if planet < 0x15 || planet == 0x18 {
            let n = self.quick_select.iter().filter(|&&q| q != 0).count();
            if let Some(q) = self.quick_select.get_mut(n) { *q = planet; }
        }
    }

    /// `0x2ae140` (from the hero's update): each area asked about within the last 10 frames lists Ratchet when he is
    /// in it.
    pub fn area_tick(&mut self, level: &crate::level::LevelData, hero: [f32; 3]) {
        let n = level.areas.len();
        self.area_ask.resize(n, 0);
        self.area_hero.resize(n, false);
        for i in 0..n {
            self.area_hero[i] = false;
            let mut t = self.area_ask[i] as i32;
            let done = crate::moby::countdown(&mut t);
            self.area_ask[i] = t as i16;
            if !done && level.in_area(i as i32, hero) { self.area_hero[i] = true; }
        }
    }

    /// `0x32ab30`'s ask: area `i` is watched for the next 10 frames; whether Ratchet was in it at the last look.
    pub fn area_has_hero(&mut self, i: i32) -> bool {
        let Ok(i) = usize::try_from(i) else { return false };
        if self.frame < 2 { return false; }
        if i < self.area_ask.len() { self.area_ask[i] = 10; }
        self.area_hero.get(i).copied().unwrap_or(false)
    }

    /// `0x3082e0(k, …)` (L02; L01 `0x2f9bd8`): chunk `k`'s world (its tfrags and collision) in place of the current
    /// one: the variant is `k` at once, the engine swaps the world after the tick. Nothing when `k` is in place
    /// already. The objects switch through crate::moby::Ctx::switch_chunk, which adds the sound part.
    pub fn switch_chunk(&mut self, k: i32) {
        if self.variant == k { return; }
        self.variant = k;
        self.chunk_request = Some(k);
    }

    /// `0x2dd378(n)` (L01; L00 `0x2e7c90`): the blocking fade — `n` frames drawn with the game stopped, frame `i`
    /// covered in black at alpha `0x80 − (n − 1 − i)·0x80 / n` (full on the last); the game then goes on with no fade.
    /// The original runs the frames inside the caller's tick and the caller goes on after them; here the frames run
    /// before the next tick (the engine, from the frame drawn after this one), so a caller does the rest of its work
    /// on its next tick. Its callers: Oozla's transporter 0x0e38 and boss 0x0a54 (crate::moby::classes::swamp_monster).
    pub fn blocking_fade(&mut self, n: i32) {
        if 0 < n { self.held_fade = Some((0, n as u32)); }
    }

    /// `0x3132a8(mission)`: the level's mission done (bit 7).
    pub fn mission_done(&mut self, mission: u8) {
        if mission == 0xff { return; }
        if let Some(b) = self.missions.get_mut(self.level.max(0) as usize * 0x10 + mission as usize) { *b |= 0x80; }
    }

    /// `0x2f5270(text, slot)`: ask for a help text — only with no panel up or asked for, the slot not off, past the
    /// sixth frame.
    pub fn help(&mut self, text: i32, slot: i32) -> bool {
        if self.help_state != 0 || self.help_req.is_some() || self.frame <= 5 { return false; }
        if self.help_counts.get(slot.max(0) as usize).copied().unwrap_or(-1) == -1 { return false; }
        self.help_req = Some((text, slot));
        // `0x307d80`: a new text starts unshifted.
        self.help_shift = 0;
        self.help_shift_ticks = 0;
        true
    }

    /// `0x2ebbe0(text, slot)`: a help text queued (up to 7, each text once) for when the panel can take it
    /// ([`GameState::help_queue_tick`]).
    pub fn help_later(&mut self, text: i32, slot: i32) {
        if 7 <= self.help_queue.len() || self.help_queue.iter().any(|&(t, _)| t == text) { return; }
        self.help_queue.push((text, slot));
    }

    /// L03 `0x2f61e8`: the help panel put away — with none up the text asked for is dropped; one up goes out (states
    /// 1..3 straight to 7, 4 and 5 through 6: crate::help::Panel::tick takes [`GameState::help_close`]). `slot`: only
    /// when the text asked for or up is that slot's (the callers' test of `0x2820a0`).
    pub fn help_cancel(&mut self, slot: Option<i32>) {
        if self.help_state == 0 {
            if self.help_req.is_some_and(|(_, s)| slot.map_or(true, |k| k == s)) { self.help_req = None; }
        } else {
            self.help_close = Some(slot.unwrap_or(-1));
        }
    }

    /// `0x2ebcd0`, a frame: the queue's first asked for, taken off once the panel takes it.
    pub fn help_queue_tick(&mut self) {
        if let Some(&(text, slot)) = self.help_queue.first() {
            if self.help(text, slot) { self.help_queue.remove(0); }
        }
    }

    /// `0x307ce0(y, hold)`: the help panel shifted by `y` for the next `hold` frames.
    pub fn help_offset(&mut self, y: i32, hold: i32) {
        self.help_shift = y;
        self.help_shift_ticks = hold + 1;
    }

    /// A help slot's count.
    pub fn help_count(&self, slot: usize) -> i16 { self.help_counts.get(slot).copied().unwrap_or(0) }

    /// `0x2e4450(mission)`: the mission's rank, how many of its enemies come (the placed records' word 9 against
    /// it, crate::moby::SpawnRules): 3 in the challenge mode (`0x1a7a12`), else `3 − stat / 100`, at least 1. The stat
    /// (`0x2e43a8`) weighs ten of the player's counters (`0x1a24a8`) by the level's table (`0x25ed60`: per mission
    /// 0x28 bytes of `{counter row, counter, weight}`); the port keeps no counters yet, so it is 0 and the rank 3, as
    /// on a fresh game.
    pub fn mission_rank(&self, _mission: u8) -> u8 { 3 }

    /// The two progress bits of a mission's sub-mission on this level.
    pub fn mission(&self, mission: u8, sub: u8) -> u8 {
        let b = self.missions.get(self.level.max(0) as usize * 0x10 + mission as usize).copied().unwrap_or(0);
        (b >> ((sub & 0xf) * 2)) & 3
    }

    pub fn set_mission(&mut self, mission: u8, sub: u8, v: u8) {
        let i = self.level.max(0) as usize * 0x10 + (mission & 0xf) as usize;
        if let Some(b) = self.missions.get_mut(i) {
            let k = (sub & 3) * 2;
            *b = (*b & !(3 << k)) | ((v & 3) << k);
        }
    }

    /// `0x2d61d0`: the health the XP gives (4 + one a level of `HP_LEVELS`), and the XP of the level reached and of
    /// the next.
    pub fn xp_health(&self) -> (i32, [i32; 2]) {
        let x = self.xp >> 5;
        let (mut hp, mut cum, mut last) = (4, 0i32, 0i32);
        let mut i = 0;
        while cum <= x {
            if 0 < i { hp += 1; }
            last = cum;
            i += 1;
            if 0x4c < i || HP_LEVELS.len() <= i { break; }
            cum += HP_LEVELS[i] as i32;
        }
        (hp, [last, cum])
    }

    /// The HUD's fraction of the XP interval between health upgrades (L00 `0x441788`).
    pub fn health_xp_progress(&self) -> f32 {
        let [reached, next] = self.level_xp;
        let span = next - reached;
        if span <= 0 { return 0.0; }
        let earned = ((self.xp >> 5) - reached).clamp(0, span);
        earned as f32 / span as f32
    }

    /// `0x2d6258`'s health part (every 16th frame and the first): the health limit = the XP's + the nanotech
    /// upgrades; a change fills the health (a rise past frame 10 shows the bar, `show_health`, and plays the level's
    /// sound 6, `0x360750(6, 0, 0)` at `0x2d6360`).
    pub fn health_tick(&mut self, hp: &mut i32) {
        if self.frame & 0xf == 1 && self.frame != 1 { return; }
        let (h, lv) = self.xp_health();
        self.level_xp = lv;
        let max = h + self.nanotech.iter().filter(|&&n| n).count() as i32;
        if max != self.max_health {
            if 10 < self.frame && self.max_health < max {
                self.show_health = Some(0x168);
                self.level_sounds.push(6);
            }
            self.max_health = max;
            *hp = max;
        }
    }

    /// `0x2adf18(3)`: the back slot's item (`0x2afc68`: with Clank the Heli-Pack 2, or 3 with the Thruster-Pack).
    pub fn pack(&self) -> i32 { if self.clank { if self.thruster { 3 } else { 2 } } else { -1 } }

    /// The 3-bit count of uid `uid` (`0x2e4670`'s read).
    pub fn uid_count(&self, uid: i16) -> u8 {
        let b = self.uid_bits.get((uid as i32 >> 1).max(0) as usize).copied().unwrap_or(0);
        if uid & 1 != 0 { (b >> 4) & 7 } else { b & 7 }
    }

    /// Bit 3 of uid `uid`'s nibble.
    pub fn uid_flag(&self, uid: i16) -> bool {
        let b = self.uid_bits.get((uid as i32 >> 1).max(0) as usize).copied().unwrap_or(0);
        (if uid & 1 != 0 { b >> 4 } else { b }) & 8 != 0
    }

    /// The count cleared (bit 3 kept).
    pub fn clear_uid(&mut self, uid: i16) {
        let Some(b) = self.uid_bits.get_mut((uid as i32 >> 1).max(0) as usize) else { return };
        if uid & 1 != 0 { *b &= 0x8f } else { *b &= 0xf8 }
    }

    /// The count up by one (at most 7).
    pub fn count_uid(&mut self, uid: i16) {
        let Some(b) = self.uid_bits.get_mut((uid as i32 >> 1).max(0) as usize) else { return };
        if uid & 1 != 0 {
            if (*b >> 4) & 7 != 7 { *b += 0x10; }
        } else if *b & 7 != 7 {
            *b += 1;
        }
    }

    /// Bit 3 set, the count cleared.
    pub fn set_uid_flag(&mut self, uid: i16) {
        let Some(b) = self.uid_bits.get_mut((uid as i32 >> 1).max(0) as usize) else { return };
        if uid & 1 != 0 { *b = (*b | 0x80) & 0x8f } else { *b = (*b | 8) & 0xf8 }
    }

    /// An object gone (`0x31adc0`, `0x381e60`): marked since the checkpoint (the mission + 2), and for good when
    /// its mission is none or running and not the table's.
    pub fn uid_gone(&mut self, uid: i16, mission: u8) {
        let u = uid.max(0) as usize;
        if let Some(p) = self.uid_pending.get_mut(u) { *p = mission.wrapping_add(2); }
        let lv = self.missions.get(self.level.max(0) as usize * 0x10 + mission as usize).copied().unwrap_or(0);
        if mission == 0xff || (self.mission_table.get(mission as usize).copied().unwrap_or(0) & 0x80 == 0 && lv & 0x80 != 0) {
            if let Some(d) = self.uid_dead.get_mut(u) { *d = mission.wrapping_add(2); }
        }
    }

    /// `0x359b20`: the checkpoint — the position and angles kept, and what happened since the last one made
    /// permanent (a pending uid of no mission or a running one: gone for good, its save count + 1).
    pub fn save_checkpoint(&mut self, pos: [f32; 3], rot: [f32; 3]) {
        for u in 0..self.uid_pending.len().min(0x7ff) {
            let v = self.uid_pending[u];
            if v == 0 { continue; }
            let lv = self.missions.get(self.level.max(0) as usize * 0x10 + (v as usize).wrapping_sub(2) % 0x10).copied().unwrap_or(0);
            if v == 1 || lv & 0x80 != 0 {
                self.uid_dead[u] = v;
                self.bump_uid(u as i16);
            }
        }
        self.checkpoint = Some((pos, rot));
        self.checkpoint_bits = self.uid_bits.clone();
        self.checkpoint_chunk = self.variant;
        // The block's head: the state log (`0x2eaed0(copy, log, 0x404)`).
        self.checkpoint_log = self.state_log.clone();
    }

    /// The level restarted from the checkpoint (`0x2b31f0`'s request): the uid bits as it kept them, nothing pending.
    pub fn restart(&mut self) {
        if !self.checkpoint_bits.is_empty() { self.uid_bits = self.checkpoint_bits.clone(); }
        // `0x359d58`: the checkpoint's block back (its state log replayed on the respawned mobys,
        // crate::save::replay_log), or with none the block cleared.
        self.state_log = if self.checkpoint.is_some() { self.checkpoint_log.clone() } else { Vec::new() };
        self.uid_pending.iter_mut().for_each(|p| *p = 0);
        if self.checkpoint.is_some() { self.switch_chunk(self.checkpoint_chunk); }
    }

    /// `0x2b31f0`'s count: a death on this level.
    pub fn count_death(&mut self) {
        if let Some(d) = usize::try_from(self.level).ok().and_then(|l| self.deaths.get_mut(l)) { *d += 1; }
    }

    /// The count + 1 (saturating at 7).
    pub fn bump_uid(&mut self, uid: i16) {
        let Some(b) = self.uid_bits.get_mut((uid as i32 >> 1).max(0) as usize) else { return };
        if uid & 1 != 0 { if (*b >> 4) & 7 != 7 { *b += 0x10; } } else if *b & 7 != 7 { *b += 1; }
    }
}
