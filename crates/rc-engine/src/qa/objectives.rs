//! Observe the authored mission catalogue and the actual completion conditions during a QA run.

use crate::play::Play;
use rc_game::travel::{missions::{self, Flags}, MAKTAR};

pub(super) struct Objectives {
    entries: Vec<Objective>,
    aranos_exit_scene_played: bool,
    aranos_escape_complete: bool,
    maktar_bridges_crossed: bool,
    wupash_fight_won: bool,
    wupash_arrival_complete: bool,
    yeedil_ending_movies: u8,
    yeedil_victory: bool,
}

struct Objective {
    level: usize,
    row: usize,
    mission: missions::Mission,
    witness: Witness,
    previous: Option<bool>,
}

enum Witness {
    MissionTable,
    AranosEscape,
    MaktarBridges,
    WupashFight,
    YeedilProtopet,
}

impl Objectives {
    pub(super) fn load() -> anyhow::Result<Self> {
        let overlay = crate::level_wad::overlay(&crate::disc_source::data_root(), 0)?;
        let tables = missions::read_tables(crate::disc_source::boot_revision(), &|address, length| {
            crate::level_wad::overlay_read(&overlay, address, length)
        });
        anyhow::ensure!(tables.first().is_some_and(|t| !t.is_empty())
            && tables.get(20).is_some_and(|t| !t.is_empty()), "Missing authored campaign mission tables");
        let mut entries = Vec::new();
        for (level, table) in tables.iter().enumerate() {
            for (row, mission) in table.iter().cloned().enumerate().filter(|(_, mission)| mission.flags & 2 == 0) {
                let (kind, arg) = mission.done;
                let witness = match (level, row, kind) {
                    (0, 1, 11) => Some(Witness::AranosEscape),
                    (2, 3, 6) => Some(Witness::MaktarBridges),
                    (20, 2, 11) => Some(Witness::YeedilProtopet),
                    (25, 0, 6) => Some(Witness::WupashFight),
                    _ if missions::supports_condition(kind, arg) => Some(Witness::MissionTable),
                    _ => None,
                };
                let observable = witness.is_some();
                println!("RC_QA {{\"event\":\"objective_catalog\",\"level\":{level},\"row\":{row},\"text\":{},\"kind\":{kind},\"arg\":{arg},\"observable\":{observable}}}", mission.text);
                if let Some(witness) = witness {
                    entries.push(Objective { level, row, mission, witness, previous: None });
                }
            }
        }
        Ok(Self {
            entries, aranos_exit_scene_played: false, aranos_escape_complete: false,
            maktar_bridges_crossed: false, wupash_fight_won: false, wupash_arrival_complete: false,
            yeedil_ending_movies: 0, yeedil_victory: false,
        })
    }

    pub(super) fn wupash_victory(&mut self) {
        self.wupash_fight_won = true;
    }

    pub(super) fn observe(&mut self, play: &Play, tick: u64, playable: bool) {
        let game = &play.game;
        // The escape has no completion predicate in the mission menu. Watch its
        // actual scene, then wait until control has returned on Oozla.
        self.aranos_exit_scene_played |= game.level == 0
            && game.scenes.player.as_ref().is_some_and(|scene| scene.id == 0x23);
        self.aranos_escape_complete |= self.aranos_exit_scene_played && game.level == 1 && playable;

        // The bridge menu row stays hidden during the normal trip. Check both
        // unfolded belts and the grounded crossing at the far end of the second.
        let [x, y, z] = play.hero.pos;
        self.maktar_bridges_crossed |= game.level == MAKTAR && playable && play.hero.grounded()
            && (497.0..=503.0).contains(&x) && (363.0..=368.0).contains(&y) && (109.5..=110.5).contains(&z)
            && game.flags.get(3).is_some_and(|&flag| flag != 0)
            && game.planets.get(3).is_some_and(|&planet| planet != 0)
            && play.mobys.as_ref().is_some_and(|mobys| [610, 623].iter().all(|&placement| {
                mobys.world.mobys.iter().any(|m| m.o_class == 0x0ab0 && m.pvar_index == placement && m.state == 8)
            }));

        // Wupash's first win leaves the fight directly, then lands on Maktar.
        self.wupash_arrival_complete |= self.wupash_fight_won && game.level == MAKTAR && playable;

        // The Protopet mission has no completion predicate in the mission menu.
        // Require the defeated boss, decoded frames from both movies in order,
        // and the return from the epilogue in the same encounter.
        if game.level == 20 && !self.yeedil_victory {
            match (self.yeedil_ending_movies, play.qa_decoded_movie()) {
                (0, Some(0x1e)) => self.yeedil_ending_movies = 1,
                (1, Some(0x1f)) => self.yeedil_ending_movies = 2,
                (2, None) if playable => {
                    self.yeedil_victory = play.mobys.as_ref().is_some_and(|mobys| {
                        mobys.world.mobys.iter().any(|m| m.o_class == 0x11e0 && m.pvar_index == 496 && m.state == 21)
                    });
                }
                _ => {}
            }
        }

        let flags = Flags::of(game);
        for objective in &mut self.entries {
            let done = match objective.witness {
                Witness::MissionTable => missions::state(&flags, objective.level as i32, &objective.mission) == 2,
                Witness::AranosEscape => self.aranos_escape_complete,
                Witness::MaktarBridges => self.maktar_bridges_crossed,
                Witness::WupashFight => self.wupash_arrival_complete,
                Witness::YeedilProtopet => self.yeedil_victory,
            };
            let previous = objective.previous.replace(done);
            if previous != Some(done) {
                let Objective { level, row, .. } = objective;
                let initial = previous.is_none();
                println!("RC_QA {{\"event\":\"objective\",\"level\":{level},\"row\":{row},\"played_level\":{},\"tick\":{tick},\"done\":{done},\"initial\":{initial}}}", game.level);
            }
        }
    }
}
