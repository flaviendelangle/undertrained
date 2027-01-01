//! Capture-only scenes for documentation renders and design review. They are reachable
//! only through `UNDERTRAINED_SCREENSHOT_SCENE` alongside `UNDERTRAINED_SCREENSHOT`, which
//! already makes the window exit after one frame; a normal launch never reads this file.
//! Every value is written straight into the interface, so no account, keyring, radio or
//! recording is touched, and the timer that mirrors sensors into the ride is held while a
//! scene is shown so the fixture numbers stay on screen for the capture.
use crate::smoke::fixture_workouts;
use crate::{Actions, AppState, AppWindow, ChartBin, workout_rows};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, rc::Rc};

/// Apply a named scene. Unknown names leave the login screen, so a typo cannot pass for a
/// screen that was never rendered.
pub fn apply(ui: &AppWindow, state: &Rc<RefCell<AppState>>, scene: &str) {
    if scene == "login" {
        return;
    }
    signed_in(ui, state);
    match scene {
        "devices" => ui.set_screen(0),
        // The devices step before anything is paired, as a first launch shows it.
        "devices-empty" => {
            ui.set_screen(0);
            ui.set_trainer_state(0);
            ui.set_trainer_name("".into());
            ui.set_resistance_state(0);
            ui.set_hr_state(0);
            ui.set_hr_name("".into());
        }
        "picker" => {
            ui.set_screen(0);
            picker(ui);
        }
        "workouts" => ui.set_screen(1),
        // The library as an account without personal workouts sees it: the tests alone.
        "workouts-tests" => {
            ui.set_screen(1);
            let mut state = state.borrow_mut();
            let generation = state.library.begin();
            state.library.finish(
                generation,
                Ok(fixture_workouts()
                    .into_iter()
                    .filter(|w| w.id.is_built_in())
                    .collect()),
            );
            workout_rows(ui, &mut state);
        }
        // The library loaded with nothing in it: the free ride is the one row left.
        "workouts-empty" => {
            ui.set_screen(1);
            let mut state = state.borrow_mut();
            let generation = state.library.begin();
            state.library.finish(generation, Ok(Vec::new()));
            workout_rows(ui, &mut state);
        }
        "ready" => ui.global::<Actions>().invoke_select_workout("p:2".into()),
        // Start pressed with the trainer paired and ERG chosen: waiting for the first watts.
        "waiting" => {
            ui.global::<Actions>().invoke_select_workout("p:2".into());
            ui.set_ride_erg_enabled(true);
            ui.set_ride_waiting(true);
            // The trainer reports, but at rest: any watts would have started the ride.
            ui.set_ride_power("0".into());
            ui.set_ride_cadence("0".into());
        }
        "ready-test" => {
            ramp_plan(ui);
            ui.set_ride_summary(RAMP_SUMMARY.into());
            // No trainer paired: the check has to say so and Start stays off.
            ui.set_trainer_state(0);
            ui.set_trainer_name("".into());
            ui.set_resistance_state(0);
            ui.set_hr_state(0);
            ui.set_hr_name("".into());
            ui.set_ride_power_live(false);
            ui.set_ride_hr_live(false);
            ui.set_ride_cadence_live(false);
        }
        "riding" | "paused" => {
            ui.global::<Actions>().invoke_select_workout("p:2".into());
            riding(ui, scene == "paused");
        }
        "finishing" | "finishing-paused" => {
            ui.global::<Actions>().invoke_select_workout("p:2".into());
            riding(ui, scene == "finishing-paused");
            ui.set_leave_guard(4);
        }
        // The ride paused itself after five seconds without watts; ERG released the target.
        "auto-paused" => {
            ui.global::<Actions>().invoke_select_workout("p:2".into());
            riding(ui, true);
            ui.set_ride_auto_paused(true);
            ui.set_ride_erg_state(3);
            ui.set_ride_power("0".into());
            ui.set_ride_cadence("0".into());
            ui.set_ride_delta("".into());
            ui.set_ride_delta_state(0);
            // The simulated speed coasted through the five seconds without watts.
            ui.set_ride_speed("28.9".into());
        }
        "free" => {
            ui.global::<Actions>().invoke_start_free_ride();
            riding(ui, false);
            // Well into a free ride, so the distance carries the two figures before the
            // decimals a real session reaches.
            ui.set_ride_elapsed("38:20".into());
            ui.set_ride_distance("21.47".into());
            ui.set_ride_has_workout(false);
            ui.set_ride_guided(false);
            ui.set_ride_target("".into());
            ui.set_ride_target_level(-1.0);
            ui.set_ride_band_level(0.0);
            ui.set_ride_delta("".into());
            ui.set_ride_delta_state(0);
        }
        "finished" => {
            ui.global::<Actions>().invoke_select_workout("p:2".into());
            riding(ui, false);
            finished(ui);
        }
        "ramp-stopping" | "ramp-cooldown" => {
            let mut player = ramp_plan(ui);
            let stopping = scene == "ramp-stopping";
            // Stop at 17:58, two seconds before the 360 W step. Recovery starts at 18:08.
            let (elapsed, power, cadence, hr) = if stopping {
                (1087.0, 0.0, 0.0, 176.0)
            } else {
                player.finish_ramp(1088.0);
                (1148.0, 78.0, 72.0, 151.0)
            };
            let live = crate::Live {
                power: Some(power),
                cadence: Some(cadence),
                heart_rate: Some(hr),
            };
            ui.set_ride_present(true);
            ui.set_ride_phase(1);
            ui.set_ride_elapsed(crate::recording_view::elapsed(elapsed).into());
            ui.set_ride_ramp_stopping(stopping);
            ui.set_ride_erg_enabled(true);
            ui.set_ride_erg_state(if stopping { 3 } else { 2 });
            ui.set_ride_erg_watts(if stopping { "" } else { "75" }.into());
            ui.set_ride_speed(if stopping { "31.2" } else { "17.4" }.into());
            ui.set_ride_distance(if stopping { "8.71" } else { "9.86" }.into());
            // The best continuous minute was the 340 W step: the estimate is known from
            // the first second of recovery and never changes afterwards.
            if !stopping {
                estimate(ui, Some((255, 340)));
            }
            crate::apply_live(ui, &live);
            crate::refresh_step(ui, &player, &live, elapsed);
            let plan = player.plan();
            let scale = crate::plan_ceiling(plan) / 100.0 * plan.reference_ftp;
            let target = f64::from(player.snapshot(elapsed).target_watts.unwrap());
            ui.set_ride_target_level((target / scale) as f32);
            ui.set_ride_band_level((crate::recording_view::power_tolerance(target) / scale) as f32);
            ui.set_ride_power_level((power / scale) as f32);
            ui.set_ride_power_zone(1);
            chart(ui, false);
        }
        // The ramp's summary: ridden to exhaustion and through the cool-down, finished by
        // hand during the ramp with a valid minute behind, and ended without usable power.
        "ramp-finished" | "ramp-finished-early" | "ramp-finished-missing" => {
            let mut player = ramp_plan(ui);
            let (elapsed, ftp) = match scene {
                "ramp-finished-early" => (1012.0, Some((240, 320))),
                "ramp-finished-missing" => (1148.0, None),
                _ => (1748.0, Some((255, 340))),
            };
            if scene != "ramp-finished-early" {
                player.finish_ramp(1088.0);
            }
            finished_test(ui, &player, elapsed, ftp);
            ui.set_ride_avg_power("201 W".into());
            ui.set_ride_max_power("352 W".into());
            ui.set_ride_max_hr("183 bpm".into());
            ui.set_ride_distance("13.92".into());
            ui.set_ride_avg_speed("28.7".into());
            ui.set_ride_max_speed("44.1".into());
            ui.set_ride_folder(
                "/home/flavien/.local/share/undertrained-indoor/rides/2026-12-16-ramp-test".into(),
            );
            ui.set_ride_activity_name("Ramp test".into());
        }
        // The 20-minute test, before the ride and on its summary.
        "ready-test-20" => {
            twenty_plan(ui);
        }
        "test-20-finished" => {
            let player = twenty_plan(ui);
            finished_test(ui, &player, 2520.0, Some((249, 262)));
            ui.set_ride_avg_power("188 W".into());
            ui.set_ride_max_power("339 W".into());
            ui.set_ride_max_hr("179 bpm".into());
            ui.set_ride_distance("22.46".into());
            ui.set_ride_avg_speed("32.1".into());
            ui.set_ride_max_speed("43.0".into());
            ui.set_ride_folder(
                "/home/flavien/.local/share/undertrained-indoor/rides/2026-12-16-20-minute-ftp-test"
                    .into(),
            );
            ui.set_ride_activity_name("20-minute FTP test".into());
        }
        _ => eprintln!("Unknown scene {scene}; showing the login screen"),
    }
}

/// The server's own summary of the ramp test, as the workout card carries it.
const RAMP_SUMMARY: &str = "5 min easy, then 1-minute steps starting at 100 W and increasing by 20 W, up to 640 W. Stop pedaling when you cannot hold the target. After 10 seconds, a 10-minute cooldown starts. FTP is estimated from 75% of your best continuous minute during the ramp.";

/// The estimate as Rust projects it: the rounded FTP and the measured watts behind it,
/// or nothing when the test's power data was missing.
fn estimate(ui: &AppWindow, ftp: Option<(u16, u16)>) {
    ui.set_ride_ftp_estimate(ftp.map(|(w, _)| w.to_string()).unwrap_or_default().into());
    ui.set_ride_ftp_source(ftp.map(|(_, w)| w.to_string()).unwrap_or_default().into());
}

/// A test's summary: the fixture ride's figures, the plan where `elapsed` left it (the
/// cool-down or the ramp step the rider finished in) and the estimate, if any.
fn finished_test(
    ui: &AppWindow,
    player: &crate::player::Player,
    elapsed: f64,
    ftp: Option<(u16, u16)>,
) {
    finished(ui);
    ui.set_ride_elapsed(crate::recording_view::elapsed(elapsed).into());
    let live = crate::sensors::Live::default();
    crate::refresh_step(ui, player, &live, elapsed);
    estimate(ui, ftp);
}

fn twenty_plan(ui: &AppWindow) -> crate::player::Player {
    ui.global::<Actions>()
        .invoke_select_workout("b:fixture-step-test".into());
    let plan = crate::smoke::fixture_ftp_plan("ftp-test-20");
    ui.set_ride_name("20-minute FTP test".into());
    ui.set_ride_meta("45 min".into());
    ui.set_ride_summary("5 min progressive warm-up, three 20-second openers, 3 min easy, 5 min hard, and 6 min easy. Then a self-paced 20-minute test with ERG released, followed by 5 min cooldown. FTP is estimated from 95% of your average test power.".into());
    crate::apply_ride_plan(ui, Some(&plan));
    crate::player::Player::new(plan)
}

fn ramp_plan(ui: &AppWindow) -> crate::player::Player {
    ui.global::<Actions>()
        .invoke_select_workout("b:fixture-step-test".into());
    let plan = crate::smoke::fixture_ftp_plan("ramp-test");
    ui.set_ride_name("Ramp test".into());
    ui.set_ride_meta("Variable, up to 43 min".into());
    crate::apply_ride_plan(ui, Some(&plan));
    crate::player::Player::new(plan)
}

fn signed_in(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    ui.set_logged_in(true);
    ui.set_session_live(true);
    ui.set_rider_name("Flavien".into());
    ui.set_bluetooth_state(1);
    ui.set_ant_state(1);
    ui.set_trainer_state(3);
    ui.set_trainer_name("KICKR CORE 1A2B".into());
    ui.set_resistance_state(1);
    ui.set_power("212".into());
    ui.set_cadence("88".into());
    ui.set_hr_state(3);
    ui.set_hr_name("H10 9F3C".into());
    ui.set_heart_rate("141".into());
    ui.set_ride_power("212".into());
    ui.set_ride_power_live(true);
    ui.set_ride_hr("141".into());
    ui.set_ride_hr_live(true);
    ui.set_ride_cadence("88".into());
    ui.set_ride_cadence_live(true);
    let mut state = state.borrow_mut();
    let generation = state.library.begin();
    state.library.finish(generation, Ok(fixture_workouts()));
    workout_rows(ui, &mut state);
}

fn picker(ui: &AppWindow) {
    ui.set_picker_role(0);
    ui.set_scanning(false);
    ui.set_nearby(ModelRc::new(VecModel::from(vec![
        crate::NearbyDevice {
            id: "hci0/dev_AA_BB_CC_DD_1A_2B".into(),
            name: "KICKR CORE 1A2B".into(),
            kind: 0,
            transport: 0,
            suffix: "DD1A2B".into(),
            signal_level: 3,
            saved: true,
        },
        crate::NearbyDevice {
            id: "hci0/dev_AA_BB_CC_DD_77_10".into(),
            name: "ASSIOMA DUO".into(),
            kind: 2,
            transport: 0,
            suffix: "DD7710".into(),
            signal_level: 1,
            saved: false,
        },
        crate::NearbyDevice {
            id: "ant:17:9021:1".into(),
            name: "FE-C 9021".into(),
            kind: 0,
            transport: 1,
            suffix: "9021".into(),
            signal_level: -1,
            saved: false,
        },
    ])));
    ui.set_picker_open(true);
}

/// Four minutes into the fixture plan: the work step at 300 W, on target, ERG holding.
fn riding(ui: &AppWindow, paused: bool) {
    ui.set_ride_present(true);
    ui.set_ride_phase(if paused { 2 } else { 1 });
    ui.set_ride_elapsed("4:05".into());
    ui.set_ride_paused_for("0:12".into());
    ui.set_ride_power("291".into());
    ui.set_ride_hr("158".into());
    ui.set_ride_cadence("92".into());
    // Simulated from power, as the ride screen shows them: the speed at 291 W on the
    // website's defaults, and the road covered in four minutes from a warm-up.
    ui.set_ride_speed("33.4".into());
    ui.set_ride_distance("2.14".into());
    ui.set_ride_workout_progress(0.583);
    ui.set_ride_workout_remaining("2:55".into());
    ui.set_ride_step_number(2);
    ui.set_ride_step_start(0.2857);
    ui.set_ride_step_share(0.4286);
    ui.set_ride_step_duration("3:00".into());
    ui.set_ride_step_target("120 %".into());
    ui.set_ride_step_role(2);
    ui.set_ride_step_note("Hold it".into());
    ui.set_ride_step_remaining("0:55".into());
    ui.set_ride_step_remaining_seconds(55);
    ui.set_ride_step_progress(0.694);
    ui.set_ride_step_cadence("95".into());
    ui.set_ride_target("300".into());
    ui.set_ride_target_zone(6);
    ui.set_ride_delta("-9 W".into());
    ui.set_ride_delta_state(1);
    ui.set_ride_next_duration("1:00".into());
    ui.set_ride_next_target("".into());
    ui.set_ride_next_zone(0);
    ui.set_ride_next_role(4);
    ui.set_ride_erg_enabled(true);
    ui.set_ride_erg_state(2);
    ui.set_ride_erg_watts("300".into());
    ui.set_ride_power_level(0.882);
    ui.set_ride_target_level(0.909);
    ui.set_ride_band_level(0.045);
    ui.set_ride_power_zone(6);
    chart(ui, false);
}

fn finished(ui: &AppWindow) {
    ui.set_ride_phase(3);
    ui.set_ride_elapsed("7:12".into());
    ui.set_ride_workout_complete(true);
    ui.set_ride_workout_progress(1.0);
    ui.set_ride_step_number(4);
    ui.set_ride_avg_power("214 W".into());
    ui.set_ride_max_power("331 W".into());
    ui.set_ride_avg_hr("149 bpm".into());
    ui.set_ride_max_hr("171 bpm".into());
    ui.set_ride_avg_cadence("89 rpm".into());
    ui.set_ride_distance("4.08".into());
    ui.set_ride_avg_speed("34.0".into());
    ui.set_ride_max_speed("41.6".into());
    ui.set_ride_save_state(1);
    ui.set_ride_folder(
        "/home/flavien/.local/share/undertrained-indoor/rides/2026-09-25-vo2-max".into(),
    );
    ui.set_ride_activity_name("VO2 max 5 × 3".into());
    ui.set_ride_erg_enabled(false);
    ui.set_ride_erg_state(0);
    chart(ui, true);
}

/// A plausible ten minutes: a warm-up, a block at threshold, a gap where a strap dropped.
fn chart(ui: &AppWindow, whole: bool) {
    let bins: Vec<ChartBin> = (0..300)
        .map(|i| {
            let t = i as f64 / 300.0;
            let power = if whole {
                if t < 0.28 {
                    0.32 + 0.15 * t / 0.28
                } else if t < 0.72 {
                    0.86 + 0.05 * ((i % 7) as f64 / 7.0)
                } else if t < 0.86 {
                    0.2
                } else {
                    0.36
                }
            } else if t < 0.4 {
                0.35 + 0.12 * ((i % 11) as f64 / 11.0)
            } else {
                0.84 + 0.06 * ((i % 5) as f64 / 5.0)
            };
            let zone = if power > 0.8 {
                6
            } else if power > 0.45 {
                3
            } else {
                2
            };
            let gap = (120..140).contains(&i);
            ChartBin {
                has_power: !(whole && i > 296),
                power: power as f32,
                zone,
                has_hr: !gap,
                hr: (0.3 + 0.55 * power) as f32,
            }
        })
        .collect();
    ui.set_ride_chart_bins(300);
    ui.set_ride_chart(ModelRc::new(VecModel::from(bins)));
    ui.set_ride_chart_top("↑ 340 W".into());
    ui.set_ride_chart_hr_range("112–171 bpm".into());
}
