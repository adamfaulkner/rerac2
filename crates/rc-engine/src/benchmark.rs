//! Wall-clock timing of a single windowed gameplay route.

use bevy::prelude::*;
use std::{sync::atomic::{AtomicBool, AtomicU64, Ordering}, time::Instant};

static MEASURING: AtomicBool = AtomicBool::new(false);
static PHASE_US: [AtomicU64; 14] = [const { AtomicU64::new(0) }; 14];

pub enum Phase {
    ActorUpdate = 0,
    CollisionSnapshot = 1,
    Camera = 2,
    PlacedActorRenderState = 3,
    Audio = 4,
    CreatedActors,
    PlacedActorLod,
    PlacedPose,
    TerrainLod,
    TieLod,
    Indices,
    Particles,
    Hud,
    VertexDataUpload,
}

pub struct Scope(Option<(Phase, Instant)>);

pub fn scope(phase: Phase) -> Scope {
    Scope(MEASURING.load(Ordering::Relaxed).then(|| (phase, Instant::now())))
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some((phase, start)) = self.0.take() {
            PHASE_US[phase as usize].fetch_add(start.elapsed().as_micros() as u64, Ordering::Relaxed);
        }
    }
}

pub fn note_script_input(tick: u64) {
    #[cfg(all(target_os = "linux", feature = "gles"))]
    linux::note_script_input(tick);
    #[cfg(not(all(target_os = "linux", feature = "gles")))]
    let _ = tick;
}

pub fn configure(app: &mut App, headless: bool) -> anyhow::Result<()> {
    let Some(value) = std::env::var_os("RC_BENCH_SECONDS") else {
        return Ok(());
    };
    #[cfg(all(target_os = "linux", feature = "gles"))]
    {
        let seconds: u64 = value.to_string_lossy().parse()?;
        anyhow::ensure!(
            (15..=600).contains(&seconds) && seconds.is_multiple_of(5),
            "RC_BENCH_SECONDS must be a multiple of 5 between 15 and 600"
        );
        anyhow::ensure!(!headless, "EGL timing requires a window");
        anyhow::ensure!(
            !crate::determinism::deterministic()
                && crate::determinism::dump_frames().is_none()
                && std::env::var_os("RC_SCREENSHOT").is_none()
                && !crate::front_end::requested(),
            "Timing requires a gameplay level and a realtime run without captures"
        );
        linux::configure(app, seconds)
    }
    #[cfg(not(all(target_os = "linux", feature = "gles")))]
    {
        let _ = (app, headless, value);
        anyhow::bail!("RC_BENCH_SECONDS requires a Linux build with GLES")
    }
}

#[cfg(all(target_os = "linux", feature = "gles"))]
mod linux {
    use super::*;
    use crate::play::Play;
    use std::{
        sync::Mutex,
        time::Duration,
    };

    static PRESENTS: Mutex<Presents> = Mutex::new(Presents {
        first: None,
        trace: None,
    });
    const WARMUP: Duration = Duration::from_secs(5);
    const START_TIMEOUT: Duration = Duration::from_secs(120);
    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static FIRST_INPUT: AtomicU64 = AtomicU64::new(u64::MAX);

    pub(super) fn note_script_input(tick: u64) {
        if ACTIVE.load(Ordering::Relaxed) && FIRST_INPUT.load(Ordering::Relaxed) == u64::MAX {
            FIRST_INPUT.store(tick, Ordering::Relaxed);
            println!("RC_BENCH route input at script tick {tick}");
        }
    }

    struct Presents {
        first: Option<Instant>,
        trace: Option<Trace>,
    }

    struct Trace {
        begin: Instant,
        end: Instant,
        offsets_us: Vec<u64>,
        overflow: bool,
    }

    #[derive(Resource)]
    struct Benchmark {
        duration: Duration,
        timeout: Instant,
        warmup_end: Option<Instant>,
        window: Option<Window>,
    }

    struct Window {
        end: Instant,
        level: i32,
        play_time: i32,
        fixed_ticks: u64,
        gameplay_ticks: u64,
        level_changed: bool,
        start_tick: u64,
        end_tick: u64,
        fixed_start: Option<Instant>,
        fixed_us: u64,
        yaw: f32,
        camera_sweep_rad: f32,
        start_position: [f32; 3],
        displacement: f32,
    }

    pub(super) fn configure(app: &mut App, seconds: u64) -> anyhow::Result<()> {
        wgpu::hal::gles::set_present_observer(record_present)
            .map_err(|_| anyhow::anyhow!("EGL present timing was already configured"))?;
        ACTIVE.store(true, Ordering::Relaxed);
        app.insert_resource(Benchmark {
            duration: Duration::from_secs(seconds),
            timeout: Instant::now() + START_TIMEOUT,
            warmup_end: None,
            window: None,
        })
        .add_systems(FixedFirst, begin_fixed)
        .add_systems(FixedLast, count_ticks)
        .add_systems(Last, advance);
        Ok(())
    }

    fn begin_fixed(mut bench: ResMut<Benchmark>) {
        if let Some(window) = &mut bench.window { window.fixed_start = Some(Instant::now()); }
    }

    fn record_present() {
        let now = Instant::now();
        let mut presents = PRESENTS.lock().unwrap();
        presents.first.get_or_insert(now);
        if let Some(trace) = &mut presents.trace {
            if now >= trace.begin && now < trace.end {
                if trace.offsets_us.len() < trace.offsets_us.capacity() {
                    trace
                        .offsets_us
                        .push((now - trace.begin).as_micros() as u64);
                } else {
                    trace.overflow = true;
                }
            }
        }
    }

    fn count_ticks(mut bench: ResMut<Benchmark>, play: Option<Res<Play>>) {
        let Some(window) = &mut bench.window else {
            return;
        };
        let now = Instant::now();
        if now >= window.end {
            return;
        }
        if let Some(start) = window.fixed_start.take() {
            window.fixed_us += (now - start).as_micros() as u64;
        }
        window.fixed_ticks += 1;
        let Some(play) = play else {
            window.level_changed = true;
            return;
        };
        let game = &play.game;
        if game.level != window.level || game.play_time < window.play_time {
            window.level_changed = true;
            return;
        }
        window.gameplay_ticks += (game.play_time - window.play_time) as u64;
        window.play_time = game.play_time;
        window.end_tick = play.ticks;
        let yaw = play.camera.yaw();
        use std::f32::consts::{PI, TAU};
        window.camera_sweep_rad += ((yaw - window.yaw + PI).rem_euclid(TAU) - PI).abs();
        window.yaw = yaw;
        let [x, y, z] = play.hero.pos;
        let [a, b, c] = window.start_position;
        window.displacement = window.displacement.max(((x - a).powi(2) + (y - b).powi(2) + (z - c).powi(2)).sqrt());
    }

    fn advance(
        mut bench: ResMut<Benchmark>,
        play: Option<Res<Play>>,
        mut exit: MessageWriter<AppExit>,
    ) {
        let now = Instant::now();
        if let Some(window) = &bench.window {
            if now < window.end {
                return;
            }
            let Some(trace) = PRESENTS.lock().unwrap().trace.take() else {
                return;
            };
            let first_input = FIRST_INPUT.load(Ordering::Relaxed);
            let first_input = if first_input == u64::MAX { "null".to_owned() } else { first_input.to_string() };
            MEASURING.store(false, Ordering::Relaxed);
            let phase_us = PHASE_US.each_ref().map(|phase| phase.load(Ordering::Relaxed));
            println!(
                "RC_BENCH_PHASE_US {{\"created_actors\":{},\"placed_actor_lod\":{},\"placed_pose\":{},\"terrain_lod\":{},\"tie_lod\":{},\"indices\":{},\"particles\":{},\"hud\":{},\"vertex_data_upload\":{}}}",
                phase_us[Phase::CreatedActors as usize], phase_us[Phase::PlacedActorLod as usize],
                phase_us[Phase::PlacedPose as usize], phase_us[Phase::TerrainLod as usize],
                phase_us[Phase::TieLod as usize], phase_us[Phase::Indices as usize],
                phase_us[Phase::Particles as usize], phase_us[Phase::Hud as usize], phase_us[Phase::VertexDataUpload as usize],
            );
            println!(
                "RC_BENCH {{\"level\":{},\"seconds\":{},\"fixed_ticks\":{},\"gameplay_ticks\":{},\"level_changed\":{},\"overflow\":{},\"start_tick\":{},\"end_tick\":{},\"first_input_tick\":{},\"fixed_us\":{},\"actor_us\":{},\"collision_snapshot_us\":{},\"camera_us\":{},\"placed_actor_render_state_us\":{},\"audio_us\":{},\"camera_sweep_rad\":{},\"displacement\":{},\"present_us\":{:?}}}",
                window.level, bench.duration.as_secs(), window.fixed_ticks, window.gameplay_ticks,
                window.level_changed, trace.overflow, window.start_tick, window.end_tick, first_input,
                window.fixed_us, phase_us[0], phase_us[1], phase_us[2], phase_us[3], phase_us[4], window.camera_sweep_rad,
                window.displacement, trace.offsets_us
            );
            if trace.offsets_us.is_empty() || trace.overflow || window.level_changed {
                exit.write(AppExit::error());
            } else {
                exit.write(AppExit::Success);
            }
            return;
        }

        if now >= bench.timeout {
            eprintln!("RC_BENCH did not start gameplay with an EGL window");
            exit.write(AppExit::error());
            return;
        }
        let Some(play) = play.filter(|p| p.ticks > 0) else {
            return;
        };
        if PRESENTS.lock().unwrap().first.is_none() {
            return;
        }
        if now < *bench.warmup_end.get_or_insert(now + WARMUP) {
            return;
        }

        let end = now + bench.duration;
        // Preallocate for up to 240 presents/sec so recording never has to grow the buffer.
        let capacity = bench.duration.as_secs() as usize * 240;
        PRESENTS.lock().unwrap().trace = Some(Trace {
            begin: now,
            end,
            offsets_us: Vec::with_capacity(capacity),
            overflow: false,
        });
        bench.window = Some(Window {
            end,
            level: play.game.level,
            play_time: play.game.play_time,
            fixed_ticks: 0,
            gameplay_ticks: 0,
            level_changed: false,
            start_tick: play.ticks,
            end_tick: play.ticks,
            fixed_start: None,
            fixed_us: 0,
            yaw: play.camera.yaw(),
            camera_sweep_rad: 0.0,
            start_position: play.hero.pos,
            displacement: 0.0,
        });
        MEASURING.store(true, Ordering::Relaxed);
        println!(
            "RC_BENCH measuring level {} for {} seconds",
            play.game.level,
            bench.duration.as_secs()
        );
    }
}
