//! Observe the authored mission catalogue and the actual completion conditions during a QA run.

use rc_game::{game::GameState, travel::missions::{self, Flags}};

pub(super) struct Objectives {
    entries: Vec<Objective>,
    aranos_exit_scene_played: bool,
    aranos_escape_complete: bool,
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
                    (_, _, 0..=6 | 8 | 9) => Some(Witness::MissionTable),
                    _ => None,
                };
                let observable = witness.is_some();
                println!("RC_QA {{\"event\":\"objective_catalog\",\"level\":{level},\"row\":{row},\"text\":{},\"kind\":{kind},\"arg\":{arg},\"observable\":{observable}}}", mission.text);
                if let Some(witness) = witness {
                    entries.push(Objective { level, row, mission, witness, previous: None });
                }
            }
        }
        Ok(Self { entries, aranos_exit_scene_played: false, aranos_escape_complete: false })
    }

    pub(super) fn observe(&mut self, game: &GameState, tick: u64, playable: bool) {
        // The escape has no completion predicate in the mission menu. Watch its
        // actual scene, then wait until control has returned on Oozla.
        self.aranos_exit_scene_played |= game.level == 0
            && game.scenes.player.as_ref().is_some_and(|scene| scene.id == 0x23);
        self.aranos_escape_complete |= self.aranos_exit_scene_played && game.level == 1 && playable;
        let flags = Flags::of(game);
        for objective in &mut self.entries {
            let done = match objective.witness {
                Witness::MissionTable => missions::state(&flags, objective.level as i32, &objective.mission) == 2,
                Witness::AranosEscape => self.aranos_escape_complete,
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
