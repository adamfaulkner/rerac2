//! Observe the authored mission catalogue and the actual completion conditions during a QA run.

use rc_game::{game::GameState, travel::missions::{self, Flags}};

pub(super) struct Objectives {
    entries: Vec<Objective>,
}

struct Objective {
    level: usize,
    row: usize,
    mission: missions::Mission,
    previous: Option<bool>,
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
                let observable = matches!(kind, 0..=6 | 8 | 9);
                println!("RC_QA {{\"event\":\"objective_catalog\",\"level\":{level},\"row\":{row},\"text\":{},\"kind\":{kind},\"arg\":{arg},\"observable\":{observable}}}", mission.text);
                if observable {
                    entries.push(Objective { level, row, mission, previous: None });
                }
            }
        }
        Ok(Self { entries })
    }

    pub(super) fn observe(&mut self, game: &GameState, tick: u64) {
        let flags = Flags::of(game);
        for objective in &mut self.entries {
            let done = missions::state(&flags, objective.level as i32, &objective.mission) == 2;
            let previous = objective.previous.replace(done);
            if previous != Some(done) {
                let Objective { level, row, .. } = objective;
                let initial = previous.is_none();
                println!("RC_QA {{\"event\":\"objective\",\"level\":{level},\"row\":{row},\"played_level\":{},\"tick\":{tick},\"done\":{done},\"initial\":{initial}}}", game.level);
            }
        }
    }
}
