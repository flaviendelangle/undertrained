//! Developer validation behind `--smoke-test`. It drives the real Slint callbacks and the
//! presentation helpers with fixtures injected here. No account, keyring, network or
//! sensor hardware is touched, and nothing in this file is reachable from a normal launch.
use crate::i18n::Lang;
use crate::model::{Capabilities, Device, Reading};
use crate::player::{Plan, Segment};
use crate::recording::Phase;
use crate::sensors::{Command, Event, Radio};
use crate::workouts::{Workout, WorkoutId};
use crate::{
    Actions, AppState, AppWindow, Overlay, RideOnSignIn, apply_language, apply_live, connected,
    device_rows, disconnected, erg_answer, refresh_player, reset_session_ui, ride_on_sign_in, tick,
    workout_rows,
};
use slint::platform::{Key, WindowEvent};
use slint::{ComponentHandle, Model};
use std::{
    cell::RefCell,
    fs,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

const TRAINER_ID: &str = "hci0/dev_AA_BB_CC_DD_1A_2B";
const STRAP_ID: &str = "hci0/dev_AA_BB_CC_DD_9F_3C";
const ANT_STRAP_ID: &str = "ant:120:43220:1";
const ANT_TRAINER_ID: &str = "ant:17:9021:1";

fn press(ui: &AppWindow, key: Key) {
    let text: slint::SharedString = key.into();
    let window = ui.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

fn fixture_devices() -> Vec<Device> {
    vec![
        Device {
            id: TRAINER_ID.into(),
            name: "KICKR CORE 1A2B".into(),
            capabilities: Capabilities {
                trainer: true,
                power: true,
                cadence: true,
                ..Default::default()
            },
            rssi: Some(-48),
        },
        Device {
            id: STRAP_ID.into(),
            name: "H10 9F3C".into(),
            capabilities: Capabilities {
                heart_rate: true,
                ..Default::default()
            },
            rssi: Some(-57),
        },
        Device {
            id: "hci0/dev_AA_BB_CC_DD_77_10".into(),
            name: "ASSIOMA DUO".into(),
            capabilities: Capabilities {
                power: true,
                ..Default::default()
            },
            rssi: Some(-82),
        },
        // As the ANT+ driver names it: generic English, reworded by the interface.
        Device {
            id: ANT_STRAP_ID.into(),
            name: "Heart-rate sensor 43220 · ANT+".into(),
            capabilities: Capabilities {
                heart_rate: true,
                ..Default::default()
            },
            rssi: None,
        },
    ]
}

/// Server plans from the playback fixtures, shared by ride tests and captures.
pub fn fixture_ftp_plan(id: &str) -> Plan {
    #[derive(serde::Deserialize)]
    struct Fixture {
        plan: Plan,
    }
    let fixtures: Vec<Fixture> =
        serde_json::from_str(include_str!("../tests/fixtures/workout-player.json")).unwrap();
    fixtures
        .into_iter()
        .find(|f| f.plan.ftp_test.as_deref() == Some(id))
        .unwrap()
        .plan
}

fn segment(
    duration_seconds: u32,
    watts: Option<(f64, f64)>,
    cadence: Option<u16>,
    note: Option<&str>,
    intensity: Option<&str>,
) -> Segment {
    Segment {
        duration_seconds,
        start_watts: watts.map(|(start, _)| start),
        end_watts: watts.map(|(_, end)| end),
        cadence,
        note: note.map(str::to_owned),
        intensity: intensity.map(str::to_owned),
    }
}

/// The exact plan a current server sends with a workout: a ramp, a work step with cues, a
/// free step and a cool-down, in watts already resolved against the account's FTP.
fn fixture_plan() -> Plan {
    Plan {
        reference_ftp: 250.0,
        ftp_test: None,
        segments: vec![
            segment(
                120,
                Some((100.0, 150.0)),
                Some(90),
                Some("Easy spin, build slowly"),
                Some("warmup"),
            ),
            segment(
                180,
                Some((300.0, 300.0)),
                Some(95),
                Some("Hold it"),
                Some("work"),
            ),
            segment(60, None, None, None, Some("rest")),
            segment(60, Some((120.0, 120.0)), None, None, Some("cooldown")),
        ],
    }
}

pub(crate) fn fixture_workouts() -> Vec<Workout> {
    let workout = |id,
                   name: &str,
                   tss,
                   summary: &str,
                   profile: Vec<(u32, Option<f64>)>,
                   execution: Option<Plan>| Workout {
        id: WorkoutId::Personal(id),
        name: name.into(),
        duration_seconds: profile.iter().map(|(d, _)| d).sum(),
        duration_label: None,
        estimated_tss: tss,
        reference_ftp: None,
        summary: summary.into(),
        profile,
        execution,
    };
    vec![
        // As an older server sends it: a chart, no plan. Reference only, never played.
        workout(
            1,
            "Sweet spot 3 × 12",
            Some(72.0),
            "3 × 12 min at 90%",
            vec![
                (600, Some(55.0)),
                (720, Some(90.0)),
                (240, Some(50.0)),
                (720, Some(90.0)),
                (240, Some(50.0)),
                (720, Some(90.0)),
                (360, Some(45.0)),
            ],
            None,
        ),
        workout(
            2,
            "VO2 max 5 × 3",
            Some(78.0),
            "5 × 3 min at 118%",
            vec![(900, Some(55.0)), (180, Some(118.0)), (600, Some(45.0))],
            Some(fixture_plan()),
        ),
        workout(
            3,
            "Free ride 45",
            None,
            "No targets",
            vec![(2700, None)],
            None,
        ),
        // A shared test as the server would send it: a slug, a duration label, no TSS, and
        // timed steps flagged as a test.
        Workout {
            id: WorkoutId::BuiltIn("fixture-step-test".into()),
            name: "Step test".into(),
            duration_seconds: 1500,
            duration_label: Some("up to 25 min".into()),
            estimated_tss: None,
            reference_ftp: Some(250.0),
            summary: "Ramps until you stop".into(),
            profile: vec![(300, Some(50.0)), (1200, Some(120.0))],
            execution: Some(Plan {
                reference_ftp: 250.0,
                ftp_test: Some("ramp-test".into()),
                segments: vec![
                    segment(300, Some((125.0, 125.0)), None, None, Some("warmup")),
                    segment(1200, Some((150.0, 400.0)), None, None, Some("work")),
                ],
            }),
        },
    ]
}

/// Wait for the disk worker through the same tick the timer runs.
fn settle_save(ui: &AppWindow, state: &Rc<RefCell<AppState>>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while ui.get_ride_save_state() == 3 {
        tick(ui, &mut state.borrow_mut(), Instant::now());
        assert!(Instant::now() < deadline, "Save worker timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

type Captured = tokio::sync::mpsc::UnboundedReceiver<Command>;

/// The next resistance command captured in place of the radio, as its request number and
/// target, after checking it names the connected trainer. None when nothing went out.
fn command(captured: &mut Captured) -> Option<(u64, Option<u16>)> {
    match captured.try_recv() {
        Ok(Command::SetErg {
            device_id,
            request,
            watts,
        }) => {
            assert_eq!(device_id, TRAINER_ID, "Addressed to the connected trainer");
            Some((request, watts))
        }
        Ok(other) => panic!("unexpected command {other:?}"),
        Err(_) => None,
    }
}

/// The next captured command, which must be a release: its request number.
fn released(captured: &mut Captured) -> Option<u64> {
    command(captured).map(|(request, watts)| {
        assert_eq!(watts, None, "A release, never a target");
        request
    })
}

/// A sample from a Bluetooth sensor in `role`, stamped `at`, as the radio delivers it.
fn bluetooth_sample(state: &mut AppState, role: usize, reading: Reading, at: Instant) {
    state.sensors.observe(
        &Event::Sample {
            radio: Radio::Bluetooth,
            role,
            reading,
        },
        at,
    );
}

/// A sample from the trainer, stamped `at`, as the radio event handler feeds it.
fn trainer_reading(state: &Rc<RefCell<AppState>>, watts: i16, cadence: Option<f32>, at: Instant) {
    bluetooth_sample(
        &mut state.borrow_mut(),
        0,
        Reading {
            power: Some(watts),
            cadence,
            heart_rate: None,
        },
        at,
    );
}

/// `root` is the throwaway folder the ride callbacks record under during the smoke test.
pub fn run(ui: &AppWindow, state: &Rc<RefCell<AppState>>, root: &Path) {
    assert!(!ui.get_logged_in());
    assert!(
        ui.get_server_configured(),
        "The compiled origin must validate"
    );
    assert!(!ui.get_server_origin().is_empty());
    // Languages switch live, without persisting anything from here.
    apply_language(ui, &mut state.borrow_mut(), Lang::En);
    assert_eq!(ui.get_language(), "en");

    // A presentation-only session: no token, so nothing can reach a server or the keyring.
    ui.set_logged_in(true);
    ui.set_rider_name("Test rider".into());
    ui.set_session_live(false);
    {
        let mut state = state.borrow_mut();
        state.devices = fixture_devices();
        state.settings.trainer_id = Some(TRAINER_ID.into());
    }
    ui.global::<Actions>().invoke_save_setup();
    assert!(
        !ui.get_setup_saved(),
        "A trainer is required to finish setup"
    );

    ui.set_picker_role(0);
    device_rows(ui, &state.borrow());
    let rows = ui.get_nearby();
    assert_eq!(rows.row_count(), 2, "Straps must not appear as trainers");
    let trainer = rows.row_data(0).unwrap();
    assert_eq!(trainer.kind, 0);
    assert_eq!(trainer.transport, 0);
    assert_eq!(trainer.suffix, "_1A_2B");
    assert!(trainer.saved, "The saved trainer is marked");
    assert_eq!(trainer.signal_level, 3);
    let meter = rows.row_data(1).unwrap();
    assert_eq!(meter.kind, 2, "A bare power meter is read-only");
    assert!(!meter.saved);
    assert_eq!(meter.signal_level, 1, "Weak signal");
    ui.set_picker_role(1);
    device_rows(ui, &state.borrow());
    let rows = ui.get_nearby();
    assert_eq!(rows.row_count(), 2, "Bluetooth and ANT+ straps both list");
    assert_eq!(rows.row_data(0).unwrap().name, "H10 9F3C");
    let ant = rows.row_data(1).unwrap();
    assert_eq!(ant.transport, 1);
    assert_eq!(ant.suffix, "43220", "ANT+ rows show the device number");
    assert_eq!(ant.signal_level, -1, "No invented signal strength for ANT+");
    assert_eq!(ant.name, "Heart-rate sensor 43220 · ANT+");
    apply_language(ui, &mut state.borrow_mut(), Lang::Fr);
    assert_eq!(ui.get_language(), "fr");
    assert_eq!(
        ui.get_nearby().row_data(1).unwrap().name,
        "Capteur cardiaque 43220 · ANT+",
        "Generic ANT+ names follow the language"
    );
    assert_eq!(
        ui.get_nearby().row_data(0).unwrap().name,
        "H10 9F3C",
        "Real Bluetooth names are never translated"
    );
    // A discovery tick updates the open list in place: a new model recreates every row and
    // drops a Connect click pressed before the tick. Listed devices keep their place even
    // when the radios reorder them, and a newcomer joins at the end.
    let rows = ui.get_nearby();
    {
        let mut state = state.borrow_mut();
        state.devices.rotate_right(1);
        state.devices.insert(
            0,
            Device {
                id: "hci0/dev_AA_BB_CC_DD_5E_11".into(),
                name: "TICKR 5E11".into(),
                capabilities: Capabilities {
                    heart_rate: true,
                    ..Default::default()
                },
                rssi: Some(-40),
            },
        );
    }
    device_rows(ui, &state.borrow());
    assert!(
        ui.get_nearby() == rows,
        "The picker keeps its rows across a discovery tick"
    );
    let ids: Vec<_> = (0..rows.row_count())
        .map(|i| rows.row_data(i).unwrap().id.to_string())
        .collect();
    assert_eq!(ids, [STRAP_ID, ANT_STRAP_ID, "hci0/dev_AA_BB_CC_DD_5E_11"]);
    state.borrow_mut().devices = fixture_devices();

    let devices = fixture_devices();
    // An ANT+ trainer takes commands only once it confirmed target power over FE-C;
    // otherwise its readings are all the app uses.
    let ant_trainer = Device {
        id: ANT_TRAINER_ID.into(),
        name: "Trainer 9021 · ANT+".into(),
        capabilities: Capabilities {
            trainer: true,
            power: true,
            cadence: true,
            ..Default::default()
        },
        rssi: None,
    };
    connected(ui, &mut state.borrow_mut(), &ant_trainer, 0, false);
    assert!(ui.get_trainer_ant());
    assert_eq!(ui.get_resistance_state(), 3, "Readings only over ANT+");
    connected(ui, &mut state.borrow_mut(), &ant_trainer, 0, true);
    assert_eq!(ui.get_resistance_state(), 1, "FE-C target power confirmed");
    ui.set_picker_open(true);
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, true);
    assert!(ui.get_trainer_connected() && !ui.get_picker_open());
    assert_eq!(ui.get_trainer_state(), 2, "Connected, waiting for data");
    assert_eq!(ui.get_resistance_state(), 1, "ERG supported");
    assert!(!ui.get_trainer_ant());
    connected(ui, &mut state.borrow_mut(), &devices[3], 1, false);
    assert!(ui.get_hr_connected() && ui.get_hr_ant());
    assert_eq!(ui.get_hr_name(), "Capteur cardiaque 43220 · ANT+");
    apply_language(ui, &mut state.borrow_mut(), Lang::En);
    assert_eq!(
        ui.get_hr_name(),
        "Heart-rate sensor 43220 · ANT+",
        "Connected ANT+ names follow the language too"
    );
    connected(ui, &mut state.borrow_mut(), &devices[1], 1, false);
    assert!(ui.get_hr_connected() && !ui.get_hr_ant());

    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        assert!(state.library.finish(generation, Ok(fixture_workouts())));
    }
    workout_rows(ui, &mut state.borrow_mut());
    ui.global::<Actions>().invoke_navigate(1);
    assert_eq!(ui.get_screen(), 1);
    assert_eq!(ui.get_workouts_total(), 4);
    assert_eq!(ui.get_workouts_personal(), 3);
    assert_eq!(ui.get_workouts().row_count(), 3, "Personal cards");
    assert_eq!(
        ui.get_built_ins().row_count(),
        1,
        "Built-ins have their own section"
    );
    let first = ui.get_workouts().row_data(0).unwrap();
    assert_eq!(first.id, "p:1");
    assert!(!first.built_in);
    assert_eq!(first.meta, "1 h · 72 TSS");
    assert_eq!(
        first.profile.row_count(),
        7,
        "Every distinct step keeps its own bar"
    );
    let free = ui.get_workouts().row_data(2).unwrap();
    assert_eq!(free.meta, "45 min", "No invented TSS");
    assert_eq!(free.profile.row_count(), 1);
    assert_eq!(
        free.profile.row_data(0).unwrap().zone,
        0,
        "Free riding has no zone"
    );
    let shared = ui.get_built_ins().row_data(0).unwrap();
    assert!(shared.built_in, "Built-ins are labeled");
    assert_eq!(shared.id, "b:fixture-step-test");
    assert_eq!(
        shared.meta, "up to 25 min",
        "Built-ins use the server label"
    );
    assert!(!ui.get_workouts_filtering(), "No search yet");
    // One search over both sections: personal-only, built-in-only, none, then cleared.
    ui.global::<Actions>()
        .invoke_filter_workouts("  SWEET ".into());
    assert!(ui.get_workouts_filtering());
    assert_eq!(
        ui.get_workouts().row_count(),
        1,
        "Search is trimmed and case-insensitive"
    );
    assert_eq!(
        ui.get_built_ins().row_count(),
        0,
        "No built-in matches 'sweet'"
    );
    ui.global::<Actions>().invoke_filter_workouts("step".into());
    assert_eq!(
        ui.get_workouts().row_count(),
        0,
        "No personal match for 'step'"
    );
    assert_eq!(
        ui.get_built_ins().row_count(),
        1,
        "Built-ins are searchable on their own"
    );
    assert_eq!(
        ui.get_workouts_total(),
        4,
        "The total stays the whole library"
    );
    ui.global::<Actions>().invoke_filter_workouts("zzz".into());
    assert!(ui.get_workouts_filtering());
    assert_eq!(
        ui.get_workouts().row_count() + ui.get_built_ins().row_count(),
        0
    );
    assert_eq!(ui.get_workouts_total(), 4, "No matches keeps the library");
    assert_eq!(
        ui.get_workouts_personal(),
        3,
        "No matches never reads as an empty account"
    );
    ui.global::<Actions>().invoke_filter_workouts("   ".into());
    assert!(!ui.get_workouts_filtering(), "Blank queries do not filter");
    assert_eq!(
        ui.get_workouts().row_count() + ui.get_built_ins().row_count(),
        4
    );
    ui.global::<Actions>().invoke_filter_workouts("".into());
    assert!(!ui.get_workouts_filtering());
    assert_eq!(
        ui.get_workouts().row_count(),
        3,
        "Clearing restores personal"
    );
    assert_eq!(
        ui.get_built_ins().row_count(),
        1,
        "Clearing restores built-ins"
    );
    for key in ["p:1", "b:fixture-step-test"] {
        ui.set_workouts_notice(0);
        ui.global::<Actions>().invoke_open_workout(key.into());
        assert_eq!(
            ui.get_workouts_notice(),
            1,
            "Browser links are refused without a live session"
        );
    }
    ui.set_workouts_notice(0);

    // Selecting a card opens the ready-to-record screen; nothing is sent anywhere.
    ui.global::<Actions>().invoke_select_workout("p:2".into());
    assert_eq!(ui.get_screen(), 2);
    assert_eq!(ui.get_ride_phase(), 0, "Ready, not recording");
    assert!(ui.get_ride_has_workout());
    assert_eq!(ui.get_ride_name(), "VO2 max 5 × 3");
    assert_eq!(ui.get_selected_workout().meta, "28 min · 78 TSS");
    // The ready screen tells a guided ride from a reference-only one by the plan alone.
    assert!(ui.get_ride_guided(), "A plan makes the ride guided");
    assert!(!ui.get_ride_test());
    assert_eq!(ui.get_ride_plan_steps(), 4);
    assert_eq!(ui.get_ride_plan_total(), "7:00");
    assert!(
        ui.get_ride_plan().row_count() > 4,
        "The ramp is sliced so its slope shows"
    );
    assert!(
        ui.get_ride_erg_available(),
        "The fixture trainer advertised ERG"
    );
    assert!(!ui.get_ride_erg_enabled(), "Never on by itself");
    ui.global::<Actions>().invoke_select_workout("p:1".into());
    assert!(ui.get_ride_has_workout());
    assert!(
        !ui.get_ride_guided(),
        "A workout from an older server has no plan: reference only"
    );
    assert_eq!(ui.get_ride_plan_steps(), 0);
    ui.global::<Actions>()
        .invoke_select_workout("b:fixture-step-test".into());
    assert!(
        ui.get_ride_guided() && ui.get_ride_test(),
        "Tests play timed steps"
    );
    ui.global::<Actions>().invoke_select_workout("p:2".into());
    assert!(
        ui.get_trainer_connected() && ui.get_hr_connected(),
        "The ready screen leaves pairings alone"
    );
    // Live readings on the ready screen come from the sensors, never from the device cards.
    {
        let now = Instant::now();
        let mut state = state.borrow_mut();
        bluetooth_sample(
            &mut state,
            0,
            Reading {
                power: Some(212),
                cadence: Some(88.0),
                heart_rate: None,
            },
            now,
        );
        bluetooth_sample(
            &mut state,
            1,
            Reading {
                heart_rate: Some(141),
                ..Default::default()
            },
            now,
        );
        let live = state.sensors.live(now);
        apply_live(ui, &live);
    }
    assert_eq!(ui.get_ride_power(), "212");
    assert!(ui.get_ride_power_live() && ui.get_ride_hr_live() && ui.get_ride_cadence_live());
    assert_eq!(ui.get_ride_hr(), "141");
    {
        // A disconnect clears the reading: a dash, never a zero.
        let mut state = state.borrow_mut();
        state.sensors.disconnect(1);
        let live = state.sensors.live(Instant::now());
        apply_live(ui, &live);
    }
    assert!(!ui.get_ride_hr_live());
    assert_eq!(ui.get_ride_hr(), "—");
    assert!(ui.get_ride_power_live(), "The trainer is untouched");
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_screen(), 1);
    assert!(ui.get_selected_workout().id.is_empty());
    // A free ride is offered from the device screen and needs at least one sensor.
    ui.global::<Actions>().invoke_start_free_ride();
    assert_eq!(ui.get_screen(), 2);
    assert!(!ui.get_ride_has_workout());
    assert_eq!(ui.get_ride_phase(), 0);
    assert!(ui.get_any_sensor(), "Fixtures paired a trainer and a strap");
    disconnected(ui, &mut state.borrow_mut(), 0);
    disconnected(ui, &mut state.borrow_mut(), 1);
    assert!(!ui.get_any_sensor());
    ui.global::<Actions>().invoke_start_ride();
    assert_eq!(ui.get_ride_phase(), 0, "No sensor, no recording");
    assert!(state.borrow().ride.is_none());
    ui.global::<Actions>().invoke_close_training();
    let devices = fixture_devices();
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, true);
    connected(ui, &mut state.borrow_mut(), &devices[1], 1, false);
    // The guard, exercised on the screen state alone so no journal is written here: an active
    // ride keeps navigation open but blocks sign-out and the library's expiry from moving it.
    ui.global::<Actions>()
        .invoke_select_workout("b:fixture-step-test".into());
    ui.set_ride_phase(1);
    assert!(ui.get_ride_active());
    ui.global::<Actions>().invoke_navigate(0);
    assert_eq!(ui.get_screen(), 0, "Devices stay reachable mid-ride");
    assert!(ui.get_ride_active(), "Navigating never touches the ride");
    ui.global::<Actions>().invoke_navigate(2);
    assert_eq!(ui.get_screen(), 2);
    ui.global::<Actions>().invoke_sign_out();
    assert!(ui.get_logged_in(), "Sign-out is held back");
    assert_eq!(ui.get_leave_guard(), 2);
    assert!(
        ui.global::<Overlay>().get_open(),
        "Controls behind the guard take no focus"
    );
    press(ui, Key::Tab);
    press(ui, Key::Escape);
    assert_eq!(
        ui.get_leave_guard(),
        0,
        "Escape keeps riding from the guard's buttons"
    );
    assert!(!ui.global::<Overlay>().get_open());
    assert_eq!(ui.get_screen(), 2);
    ui.global::<Actions>().invoke_select_workout("p:1".into());
    assert_eq!(ui.get_screen(), 2);
    assert_eq!(
        ui.get_selected_workout().id,
        "b:fixture-step-test",
        "One ride at a time"
    );
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_ride_phase(), 1, "Back is refused mid-ride");
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        let without_built_in: Vec<_> = fixture_workouts()
            .into_iter()
            .filter(|w| !w.id.is_built_in())
            .collect();
        assert!(state.library.finish(generation, Ok(without_built_in)));
        workout_rows(ui, &mut state);
    }
    assert_eq!(
        ui.get_screen(),
        2,
        "A refresh that drops the workout leaves the ride alone"
    );
    ui.set_ride_phase(3);
    ui.set_ride_save_state(2);
    assert!(ui.get_ride_unsaved());
    ui.global::<Actions>().invoke_sign_out();
    assert_eq!(ui.get_leave_guard(), 2, "An unsaved ride is guarded too");
    ui.global::<Actions>().invoke_keep_riding();
    ui.set_ride_save_state(1);
    assert!(!ui.get_ride_unsaved());
    // The upload card of a saved ride. Names follow the one rule the button also uses.
    assert!(
        ui.global::<Actions>()
            .invoke_name_valid("Morning ride".into())
    );
    assert!(!ui.global::<Actions>().invoke_name_valid("   ".into()));
    assert!(
        !ui.global::<Actions>()
            .invoke_name_valid("x".repeat(201).into())
    );
    assert!(
        ui.global::<Actions>()
            .invoke_name_valid("x".repeat(200).into())
    );
    // Without a recording behind the screen nothing is sent and nothing changes.
    ui.set_ride_activity_name("Morning ride".into());
    ui.global::<Actions>().invoke_upload_ride();
    assert_eq!(ui.get_ride_upload_state(), 0, "No ride, no upload");
    assert!(!ui.get_ride_upload_submitted());
    // A running upload holds the screen: Back is refused, sign-out and other rides wait.
    ui.set_ride_upload_state(1);
    assert!(ui.get_ride_uploading());
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_screen(), 2, "Back waits for Strava's answer");
    ui.global::<Actions>().invoke_sign_out();
    assert_eq!(ui.get_leave_guard(), 2, "Sign-out waits too");
    assert!(ui.get_logged_in());
    ui.global::<Actions>().invoke_keep_riding();
    ui.global::<Actions>().invoke_navigate(1);
    assert_eq!(ui.get_screen(), 1, "Other screens stay reachable");
    ui.global::<Actions>().invoke_select_workout("p:1".into());
    assert_eq!(ui.get_screen(), 2, "Another ride waits for the answer");
    // The refresh above dropped the library row; the ride's own copy is what the screen shows.
    assert_eq!(ui.get_ride_name(), "Step test");
    assert_eq!(ui.get_ride_phase(), 3);
    ui.global::<Actions>().invoke_start_free_ride();
    assert_eq!(ui.get_screen(), 2);
    assert!(ui.get_ride_uploading(), "Nothing above touched the upload");
    ui.set_ride_upload_state(2);
    assert!(!ui.get_ride_uploading());
    ui.set_ride_phase(0);
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        assert!(state.library.finish(generation, Ok(fixture_workouts())));
        workout_rows(ui, &mut state);
    }
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_screen(), 1);
    assert_eq!(
        ui.get_ride_upload_state(),
        0,
        "Leaving a ride forgets its upload"
    );
    assert!(ui.get_ride_activity_name().is_empty());
    ui.global::<Actions>().invoke_select_workout("p:999".into());
    assert_eq!(ui.get_screen(), 1);
    assert_eq!(ui.get_workouts_notice(), 3, "Unknown ids are refused");
    ui.global::<Actions>()
        .invoke_select_workout("b:fixture-step-test".into());
    assert_eq!(ui.get_screen(), 2);
    assert!(ui.get_selected_workout().built_in);
    // A refresh that drops the selected workout returns to the list and says so.
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        workout_rows(ui, &mut state);
        assert_eq!(
            ui.get_screen(),
            2,
            "The preview stays up while a refresh is in flight"
        );
        let without_built_in: Vec<_> = fixture_workouts()
            .into_iter()
            .filter(|w| !w.id.is_built_in())
            .collect();
        assert!(state.library.finish(generation, Ok(without_built_in)));
        workout_rows(ui, &mut state);
        assert!(state.selected_workout.is_none());
    }
    assert_eq!(
        ui.get_screen(),
        1,
        "A vanished selection closes the preview"
    );
    assert_eq!(ui.get_workouts_notice(), 5);
    assert!(ui.get_selected_workout().id.is_empty());
    assert_eq!(ui.get_workouts_total(), 3);
    // An expired session while previewing: back to the list, which shows the expired-session
    // panel rather than claiming the workout was removed.
    ui.set_workouts_notice(0);
    ui.global::<Actions>().invoke_select_workout("p:1".into());
    assert_eq!(ui.get_screen(), 2);
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        assert!(
            state
                .library
                .finish(generation, Err(crate::workouts::LoadError::Unauthorized))
        );
        workout_rows(ui, &mut state);
        assert!(state.selected_workout.is_none(), "401 clears the selection");
    }
    assert_eq!(ui.get_screen(), 1, "401 closes the preview");
    assert!(ui.get_selected_workout().id.is_empty());
    assert_eq!(
        ui.get_workouts_error(),
        1,
        "The expired-session panel takes over"
    );
    assert_eq!(ui.get_workouts_total(), 0);
    assert_eq!(ui.get_workouts_notice(), 0, "No 'removed' notice on 401");
    // Back in a good state for the rest of the run, with a selection for sign-out to clear.
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        assert!(state.library.finish(generation, Ok(fixture_workouts())));
        workout_rows(ui, &mut state);
    }
    ui.global::<Actions>().invoke_select_workout("p:3".into());
    assert_eq!(ui.get_screen(), 2);

    ui.global::<Actions>().invoke_navigate(0);
    assert_eq!(ui.get_screen(), 0);
    assert!(
        ui.get_trainer_connected() && ui.get_hr_connected(),
        "Switching screens keeps pairings"
    );

    // A real ride through the callbacks, recorded under the throwaway folder: the journal,
    // the export and every guard, with nothing sent anywhere. Resistance commands are
    // captured here in place of the radio, and the clock is driven through the same tick
    // the timer runs, with instants of this test's choosing.
    assert!(ui.get_trainer_connected() && ui.get_hr_connected());
    let (sink, mut captured) = tokio::sync::mpsc::unbounded_channel();
    state.borrow_mut().commands = crate::ride::Commands::new(move |command| {
        let _ = sink.send(command);
    });
    ui.global::<Actions>().invoke_select_workout("p:2".into());
    assert_eq!(ui.get_ride_phase(), 0);
    ui.set_signing_in(true);
    ui.global::<Actions>().invoke_start_ride();
    assert!(
        state.borrow().ride.is_none(),
        "No ride while a sign-in is pending"
    );
    ui.set_signing_in(false);
    // With a trainer, Start waits for the first pedal stroke and records nothing until then.
    let pedal = |watts: i16| {
        trainer_reading(state, watts, None, Instant::now());
        tick(ui, &mut state.borrow_mut(), Instant::now());
    };
    ui.global::<Actions>().invoke_start_ride_now();
    assert!(
        state.borrow().ride.is_none(),
        "Start now only answers Start"
    );
    ui.global::<Actions>().invoke_start_ride();
    assert!(ui.get_ride_waiting(), "Start waits for power");
    assert!(
        state.borrow().ride.is_none(),
        "Nothing recorded while waiting"
    );
    pedal(0);
    assert!(
        ui.get_ride_waiting() && state.borrow().ride.is_none(),
        "A measured zero is a trainer at rest, not a pedal stroke"
    );
    ui.global::<Actions>().invoke_navigate(0);
    pedal(150);
    assert!(
        !ui.get_ride_waiting(),
        "Leaving the ride screen stands it down"
    );
    assert!(state.borrow().ride.is_none());
    ui.global::<Actions>().invoke_navigate(2);
    pedal(0);
    // ERG is chosen on the ready screen, only for a trainer that takes control, and the
    // choice is remembered for the next rides, in the smoke root rather than the rider's
    // own settings.
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(ui.get_ride_erg_enabled(), "The choice waits for the ride");
    assert!(captured.try_recv().is_err(), "Nothing sent before the ride");
    assert!(
        crate::store::load(Some(root)).unwrap().start_with_erg,
        "The choice is saved"
    );
    ui.global::<Actions>().invoke_set_erg(false);
    assert!(!ui.get_ride_erg_enabled());
    assert!(!crate::store::load(Some(root)).unwrap().start_with_erg);
    ui.global::<Actions>().invoke_set_erg(true);
    ui.global::<Actions>().invoke_select_workout("p:2".into());
    assert!(
        ui.get_ride_erg_enabled(),
        "A new ready screen shows the remembered choice"
    );
    ui.global::<Actions>().invoke_start_ride();
    assert!(ui.get_ride_waiting());
    disconnected(ui, &mut state.borrow_mut(), 0);
    pedal(0);
    assert!(
        !ui.get_ride_waiting(),
        "Losing the trainer stands the start down"
    );
    assert!(
        !ui.get_ride_erg_enabled(),
        "Not offered without the trainer"
    );
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, false);
    assert!(!ui.get_ride_erg_enabled(), "Nor on a read-only trainer");
    ui.global::<Actions>().invoke_set_erg(false);
    assert!(
        state.borrow().settings.start_with_erg,
        "A switch that is not offered changes no choice"
    );
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, true);
    assert!(
        ui.get_ride_erg_enabled(),
        "The remembered choice is back with a trainer that takes control"
    );
    // The ride copies the account it starts under. This session is a presentation-only
    // stand-in with no token: nothing below reaches a server, and it is gone again before
    // the upload card is tried.
    let owner = ("https://undertrained.invalid/".to_owned(), 7);
    state.borrow_mut().session = Some(crate::auth::Session {
        origin: owner.0.clone(),
        token: String::new(),
        athlete: crate::auth::Athlete {
            id: owner.1,
            name: "Test rider".into(),
            language: None,
        },
    });
    ui.global::<Actions>().invoke_start_ride();
    pedal(0);
    assert!(state.borrow().ride.is_none());
    pedal(150);
    state.borrow_mut().session = None;
    assert!(!ui.get_ride_waiting());
    // The first watts start the ride, and the ERG chosen before it goes on with the clock.
    assert!(ui.get_ride_erg_enabled(), "ERG goes on with the clock");
    assert_eq!(ui.get_ride_erg_state(), 1, "Pending, not held");
    assert_eq!(ui.get_ride_erg_watts(), "100", "The first step's target");
    assert_eq!(
        command(&mut captured).map(|(_, watts)| watts),
        Some(Some(100)),
        "The first target went out"
    );
    assert!(captured.try_recv().is_err(), "One command");
    // Off again, so the guided checks below start from a ride without control. Switching
    // during a ride leaves the remembered choice alone.
    ui.global::<Actions>().invoke_set_erg(false);
    assert!(state.borrow().settings.start_with_erg);
    let release = released(&mut captured).expect("Switching off releases");
    erg_answer(ui, &mut state.borrow_mut(), release, &Ok(None));
    assert!(!ui.get_ride_erg_enabled() && ui.get_ride_erg_state() == 0);
    let directory = {
        let state = state.borrow();
        let ride = &state.ride.as_ref().expect("The ride started").ride;
        assert_eq!(ride.phase(), Phase::Running);
        assert_eq!(
            ride.owner(),
            Some(&owner),
            "The account is copied at the start"
        );
        assert_eq!(ride.ftp(), Some(250.0), "The fixture test's FTP");
        ride.recording().directory().to_path_buf()
    };
    assert!(
        directory.starts_with(root),
        "Smoke rides stay in the temp root"
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !directory.join("recording.jsonl").exists() {
        assert!(
            Instant::now() < deadline,
            "Journal worker did not initialize"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(ui.get_ride_phase(), 1);
    assert_eq!(ui.get_screen(), 2);
    assert_eq!(ui.get_ride_name(), "VO2 max 5 × 3");
    ui.global::<Actions>().invoke_start_ride();
    assert_eq!(
        state
            .borrow()
            .ride
            .as_ref()
            .unwrap()
            .ride
            .recording()
            .directory(),
        directory,
        "A second start changes nothing"
    );
    ui.global::<Actions>().invoke_start_free_ride();
    assert_eq!(ui.get_screen(), 2);
    assert!(ui.get_ride_has_workout(), "One ride at a time");
    ui.global::<Actions>().invoke_sign_in();
    assert_eq!(ui.get_leave_guard(), 2, "Sign-in asks first mid-ride");
    assert!(!ui.get_signing_in());
    ui.global::<Actions>().invoke_keep_riding();
    // Samples come from the sensor model; the ride takes one per second, the first with
    // the pedal stroke that started it.
    let t0 = Instant::now();
    let at = |seconds: u64| t0 + Duration::from_secs(seconds);
    trainer_reading(state, 198, Some(86.0), at(1));
    tick(ui, &mut state.borrow_mut(), at(1));
    tick(
        ui,
        &mut state.borrow_mut(),
        at(1) + Duration::from_millis(200),
    );
    {
        let state = state.borrow();
        let samples = state.ride.as_ref().unwrap().ride.recording().samples();
        assert_eq!(samples.len(), 2, "Not a second later yet");
        assert_eq!(samples[0].live.power, Some(150.0));
        assert_eq!(samples[1].live.power, Some(198.0));
    }
    assert_eq!(ui.get_ride_power(), "198");
    ui.global::<Actions>().invoke_navigate(0);
    assert_eq!(ui.get_screen(), 0);
    assert!(ui.get_ride_active());
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Running,
        "Navigating never touches the ride"
    );
    ui.global::<Actions>().invoke_navigate(2);
    // The guide, as the timer refreshes it from the plan copied into the ride and the
    // sensor model: first step, ramp start.
    tick(
        ui,
        &mut state.borrow_mut(),
        at(1) + Duration::from_millis(300),
    );
    assert!(ui.get_ride_guided());
    assert_eq!(ui.get_ride_step_number(), 1);
    assert_eq!(ui.get_ride_plan_steps(), 4);
    assert_eq!(ui.get_ride_target(), "100", "Ramp start, no bias");
    assert_eq!(ui.get_ride_step_target(), "40 → 60 %");
    assert_eq!(ui.get_ride_step_role(), 1, "Warm-up");
    assert_eq!(ui.get_ride_step_note(), "Easy spin, build slowly");
    assert_eq!(ui.get_ride_step_cadence(), "90");
    assert!(
        !ui.get_ride_cadence_off(),
        "86 rpm against a 90 rpm cue is within five"
    );
    assert_eq!(ui.get_ride_delta(), "+98 W", "198 W measured against 100 W");
    assert_eq!(ui.get_ride_delta_state(), 2, "Over the target");
    assert_eq!(ui.get_ride_next_target(), "120 %");
    assert_eq!(ui.get_ride_next_role(), 2);
    assert!(!ui.get_ride_workout_complete());
    assert_eq!(ui.get_ride_bias(), "100 %");
    assert!(!ui.get_ride_erg_enabled() && ui.get_ride_erg_state() == 0);
    // A library refresh that drops the workout, or changes it, never reaches the ride's plan.
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        assert!(state.library.finish(generation, Ok(vec![])));
        workout_rows(ui, &mut state);
    }
    assert_eq!(ui.get_ride_plan_steps(), 4, "The ride keeps its own copy");
    assert_eq!(ui.get_ride_step_number(), 1);
    {
        let mut state = state.borrow_mut();
        let generation = state.library.begin();
        assert!(state.library.finish(generation, Ok(fixture_workouts())));
        workout_rows(ui, &mut state);
    }
    // Intensity: five percent per step, and the target follows at once.
    ui.global::<Actions>().invoke_adjust_bias(1);
    assert_eq!(ui.get_ride_bias(), "105 %");
    assert_eq!(ui.get_ride_target(), "105");
    ui.global::<Actions>().invoke_adjust_bias(-1);
    assert_eq!(ui.get_ride_bias(), "100 %");
    assert_eq!(ui.get_ride_target(), "100");
    // ERG needs a trainer that takes commands: a read-only Bluetooth trainer is refused,
    // and no command leaves the app.
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, false);
    assert!(!ui.get_ride_erg_available());
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(!ui.get_ride_erg_enabled(), "No control without support");
    assert_eq!(ui.get_ride_erg_state(), 0);
    assert!(captured.try_recv().is_err(), "Nothing sent");
    // With a supporting trainer, the explicit switch sends the current target once and
    // shows it as pending until the trainer answers. Answers are fed through the same
    // handler the radio events use.
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, true);
    assert!(ui.get_ride_erg_available());
    assert!(
        !ui.get_ride_erg_enabled(),
        "Connecting never enables control"
    );
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(ui.get_ride_erg_enabled());
    assert_eq!(ui.get_ride_erg_state(), 1, "Pending, not held");
    assert_eq!(ui.get_ride_erg_watts(), "100");
    let (request, watts) = command(&mut captured).expect("The target went out");
    assert_eq!(watts, Some(100));
    assert!(captured.try_recv().is_err(), "Once");
    // An answer to an earlier request changes nothing; the awaited one confirms the hold.
    erg_answer(ui, &mut state.borrow_mut(), request - 1, &Ok(Some(100)));
    assert_eq!(ui.get_ride_erg_state(), 1, "Old answers are ignored");
    erg_answer(ui, &mut state.borrow_mut(), request, &Ok(Some(100)));
    assert_eq!(ui.get_ride_erg_state(), 2, "Held once the trainer answered");
    assert_eq!(ui.get_ride_erg_watts(), "100");
    // Skip moves the workout clock alone: the recording's elapsed time does not jump.
    let elapsed_before = state
        .borrow()
        .ride
        .as_ref()
        .unwrap()
        .ride
        .elapsed(Instant::now());
    ui.global::<Actions>().invoke_skip_step();
    let elapsed_after = state
        .borrow()
        .ride
        .as_ref()
        .unwrap()
        .ride
        .elapsed(Instant::now());
    assert!(
        elapsed_after - elapsed_before < 1.0,
        "Skipping a two-minute step left the ride clock alone: {elapsed_before} → {elapsed_after}"
    );
    assert_eq!(ui.get_ride_step_number(), 2, "The workout moved on");
    assert_eq!(ui.get_ride_target(), "300");
    assert_eq!(ui.get_ride_step_remaining(), "3:00");
    assert_eq!(ui.get_ride_step_cadence(), "95");
    assert!(
        ui.get_ride_cadence_off(),
        "86 rpm against a 95 rpm cue is off by more than five"
    );
    assert_eq!(ui.get_ride_delta_state(), 3, "198 W is under 300 W");
    assert_eq!(ui.get_ride_erg_state(), 1, "The new target went out");
    assert_eq!(ui.get_ride_erg_watts(), "300");
    let (request, watts) = command(&mut captured).expect("The step's target went out");
    assert_eq!(watts, Some(300));
    // The trainer refusing a target switches control off, asks for one release, and says
    // so without claiming the trainer let go. The recording is untouched.
    erg_answer(
        ui,
        &mut state.borrow_mut(),
        request,
        &Err("Trainer rejected the command".into()),
    );
    assert!(!ui.get_ride_erg_enabled(), "Off after a failure");
    assert_eq!(ui.get_ride_erg_state(), 4, "Releasing, not released");
    assert_eq!(ui.get_ride_notice(), 5);
    assert_eq!(ui.get_ride_notice_detail(), "Trainer rejected the command");
    assert_eq!(ui.get_ride_phase(), 1, "Still recording");
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Running
    );
    let release = released(&mut captured).expect("One release after the failure");
    assert!(released(&mut captured).is_none(), "Exactly one");
    ui.global::<Actions>().invoke_skip_step();
    ui.global::<Actions>().invoke_adjust_bias(1);
    ui.global::<Actions>().invoke_adjust_bias(-1);
    assert!(captured.try_recv().is_err(), "No retry on its own");
    assert_eq!(ui.get_ride_step_number(), 3);
    assert_eq!(ui.get_ride_target(), "", "A free step has no target");
    assert_eq!(ui.get_ride_delta(), "");
    assert_eq!(
        ui.get_ride_erg_state(),
        4,
        "Still releasing until the trainer answers"
    );
    erg_answer(ui, &mut state.borrow_mut(), release, &Ok(None));
    assert_eq!(ui.get_ride_erg_state(), 0, "Released and off");
    assert_eq!(ui.get_ride_notice(), 5, "The failure stays explained");
    // Enabling again is the rider's call; a free step gives nothing to send.
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(ui.get_ride_erg_enabled());
    assert_eq!(ui.get_ride_erg_state(), 3, "On, nothing to hold");
    assert_eq!(
        ui.get_ride_notice(),
        0,
        "Enabling clears the failure notice"
    );
    assert!(captured.try_recv().is_err(), "Nothing to send");
    ui.global::<Actions>().invoke_skip_step();
    assert_eq!(ui.get_ride_step_number(), 4);
    assert_eq!(ui.get_ride_target(), "120");
    assert_eq!(ui.get_ride_erg_state(), 1, "A targeted step sends again");
    assert_eq!(ui.get_ride_next_duration(), "", "Last step");
    let (request, watts) = command(&mut captured).expect("The target went out");
    assert_eq!(watts, Some(120));
    erg_answer(ui, &mut state.borrow_mut(), request, &Ok(Some(120)));
    assert_eq!(ui.get_ride_erg_state(), 2);
    // Permission lost after the target was confirmed: the trainer reports it against the
    // request it was following. Control goes off, one release follows, nothing is retried.
    erg_answer(
        ui,
        &mut state.borrow_mut(),
        request,
        &Err("Trainer control permission was lost".into()),
    );
    assert!(!ui.get_ride_erg_enabled());
    assert_eq!(ui.get_ride_notice(), 5);
    let release = released(&mut captured).expect("One release after the lost permission");
    assert_eq!(ui.get_ride_erg_state(), 4);
    erg_answer(
        ui,
        &mut state.borrow_mut(),
        request,
        &Err("Trainer control permission was lost".into()),
    );
    assert!(
        released(&mut captured).is_none(),
        "A repeat changes nothing"
    );
    erg_answer(ui, &mut state.borrow_mut(), release, &Ok(None));
    assert_eq!(ui.get_ride_erg_state(), 0);
    ui.global::<Actions>().invoke_set_erg(true);
    assert_eq!(
        ui.get_ride_erg_state(),
        1,
        "Enabling again sends the target"
    );
    let (request, watts) = command(&mut captured).expect("The target went out");
    assert_eq!(watts, Some(120));
    erg_answer(ui, &mut state.borrow_mut(), request, &Ok(Some(120)));
    assert_eq!(ui.get_ride_erg_state(), 2);
    // Pause freezes the recording clock and the workout with it, and asks for a release
    // before the journal is written; the rider's choice stays on for Resume.
    ui.global::<Actions>().invoke_pause_ride();
    assert_eq!(ui.get_ride_phase(), 2);
    assert!(!ui.get_ride_auto_paused());
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Paused
    );
    assert!(ui.get_ride_erg_enabled(), "The choice survives the pause");
    assert_eq!(ui.get_ride_erg_state(), 4, "Release in flight");
    assert_eq!(ui.get_ride_erg_watts(), "");
    let release = released(&mut captured).expect("A pause releases");
    erg_answer(ui, &mut state.borrow_mut(), release, &Ok(None));
    assert_eq!(ui.get_ride_erg_state(), 3, "Paused: on, nothing held");
    let remaining = ui.get_ride_step_remaining();
    {
        let state = state.borrow();
        let ride = &state.ride.as_ref().unwrap().ride;
        let now = Instant::now();
        let later = now + Duration::from_secs(30);
        assert_eq!(
            ride.elapsed(later),
            ride.elapsed(now),
            "The clock is stopped"
        );
        let live = state.sensors.live(now);
        refresh_player(ui, ride, &live, ride.elapsed(later));
    }
    assert_eq!(
        ui.get_ride_step_remaining(),
        remaining,
        "The step waits with the clock"
    );
    assert_eq!(ui.get_ride_step_number(), 4);
    assert!(captured.try_recv().is_err(), "Nothing sent while paused");
    ui.global::<Actions>().invoke_resume_ride();
    assert_eq!(ui.get_ride_phase(), 1);
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Running
    );
    assert_eq!(ui.get_ride_step_number(), 4, "Resume does not skip");
    assert_eq!(
        ui.get_ride_erg_state(),
        1,
        "The target goes back out on resume"
    );
    assert_eq!(ui.get_ride_erg_watts(), "120");
    let (request, watts) = command(&mut captured).expect("The target went back out");
    assert_eq!(watts, Some(120));
    erg_answer(ui, &mut state.borrow_mut(), request, &Ok(Some(120)));
    assert_eq!(ui.get_ride_erg_state(), 2);
    // A dropout of a few seconds leaves control on; a trainer that stops reporting power
    // for fifteen seconds loses it: one release, a notice, the recording goes on, and
    // enabling needs a fresh reading first. The ticks run ahead of the last reading.
    let silent = Instant::now();
    tick(ui, &mut state.borrow_mut(), silent + Duration::from_secs(6));
    assert!(ui.get_ride_erg_enabled(), "A dropout keeps control");
    assert!(released(&mut captured).is_none(), "Nothing sent");
    tick(
        ui,
        &mut state.borrow_mut(),
        silent + Duration::from_secs(16),
    );
    assert!(
        !ui.get_ride_erg_enabled(),
        "Stale power switches control off"
    );
    assert_eq!(ui.get_ride_notice(), 7);
    assert_eq!(ui.get_ride_phase(), 1, "The recording goes on");
    let release = released(&mut captured).expect("One release on stale power");
    erg_answer(ui, &mut state.borrow_mut(), release, &Ok(None));
    assert_eq!(ui.get_ride_erg_state(), 0);
    // The reading expired for real: the sensor model, not the screen, decides.
    trainer_reading(state, 0, Some(0.0), Instant::now() - Duration::from_secs(6));
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(!ui.get_ride_erg_enabled(), "No fresh power, no control");
    assert_eq!(ui.get_ride_notice(), 7);
    assert!(captured.try_recv().is_err(), "Nothing sent");
    // A measured zero is a reading: a stopped rider on a live trainer may enable.
    trainer_reading(state, 0, Some(0.0), Instant::now());
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(ui.get_ride_erg_enabled(), "A real zero is fresh power");
    assert_eq!(ui.get_ride_erg_state(), 1);
    let (request, watts) = command(&mut captured).expect("The target went out");
    assert_eq!(watts, Some(120));
    erg_answer(ui, &mut state.borrow_mut(), request, &Ok(Some(120)));
    assert_eq!(ui.get_ride_erg_state(), 2);
    // The trainer dropping out switches control off and keeps the ride; a reconnection
    // does not switch it back on.
    disconnected(ui, &mut state.borrow_mut(), 0);
    assert!(!ui.get_ride_erg_enabled());
    assert_eq!(ui.get_ride_erg_state(), 0);
    assert_eq!(ui.get_ride_notice(), 6);
    assert_eq!(ui.get_ride_phase(), 1, "The ride goes on");
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, true);
    assert!(!ui.get_ride_erg_enabled(), "No reacquire on reconnect");
    assert!(
        captured.try_recv().is_err(),
        "Nothing sent to the new connection"
    );
    ui.global::<Actions>().invoke_set_erg(true);
    assert!(
        !ui.get_ride_erg_enabled(),
        "The reconnected trainer has not reported power yet"
    );
    assert_eq!(ui.get_ride_notice(), 7);
    trainer_reading(state, 180, Some(85.0), Instant::now());
    ui.global::<Actions>().invoke_set_erg(true);
    assert_eq!(ui.get_ride_erg_state(), 1);
    let (request, watts) = command(&mut captured).expect("The target went out");
    assert_eq!(watts, Some(120));
    erg_answer(ui, &mut state.borrow_mut(), request, &Ok(Some(120)));
    assert_eq!(ui.get_ride_erg_state(), 2);
    // Reaching the end asks for a release and keeps recording until Finish.
    ui.global::<Actions>().invoke_skip_step();
    assert!(ui.get_ride_workout_complete());
    assert_eq!(ui.get_ride_phase(), 1, "Recording continues as a free ride");
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Running
    );
    assert_eq!(ui.get_ride_target(), "");
    assert_eq!(ui.get_ride_step_number(), 0);
    assert!((ui.get_ride_workout_progress() - 1.0).abs() < 1e-6);
    assert_eq!(ui.get_ride_erg_state(), 4, "Release in flight");
    assert_eq!(ui.get_ride_erg_watts(), "");
    let release = released(&mut captured).expect("Completion releases");
    erg_answer(ui, &mut state.borrow_mut(), release, &Ok(None));
    assert_eq!(ui.get_ride_erg_state(), 3);
    ui.global::<Actions>().invoke_skip_step();
    assert!(captured.try_recv().is_err(), "Nothing left to skip or send");
    // Auto-pause, through the tick the timer runs: more than five seconds at a measured
    // zero pauses the ride, and the next pedal stroke resumes it. A pause the rider asked
    // for waits for Resume. A trainer that falls silent is a dropout rather than a rider
    // at rest: the clock runs through it, and only half a minute without any reading
    // pauses the ride.
    let t1 = Instant::now();
    let coast = |watts: i16, seconds: u64| {
        let at = t1 + Duration::from_secs(seconds);
        trainer_reading(state, watts, None, at);
        tick(ui, &mut state.borrow_mut(), at);
    };
    coast(160, 1);
    coast(0, 2);
    assert_eq!(ui.get_ride_phase(), 1, "Not five seconds yet");
    // A pause or a resume by the pedals settles an earlier notice, as the rider's own do.
    ui.set_ride_notice(5);
    ui.set_ride_notice_detail("Trainer rejected the command".into());
    coast(0, 7);
    assert_eq!(ui.get_ride_phase(), 2, "Five seconds at zero watts");
    assert!(ui.get_ride_auto_paused());
    assert_eq!(
        ui.get_ride_notice(),
        0,
        "The pedals' pause settles the notice"
    );
    assert_eq!(ui.get_ride_notice_detail(), "");
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Paused
    );
    coast(0, 8);
    assert_eq!(ui.get_ride_phase(), 2, "A zero does not resume");
    ui.set_ride_notice(5);
    ui.set_ride_notice_detail("Trainer rejected the command".into());
    coast(160, 9);
    assert_eq!(ui.get_ride_phase(), 1, "The next pedal stroke resumes");
    assert!(!ui.get_ride_auto_paused());
    assert_eq!(ui.get_ride_notice(), 0, "The pedals' resume settles it too");
    assert_eq!(ui.get_ride_notice_detail(), "");
    assert_eq!(
        state.borrow().ride.as_ref().unwrap().ride.phase(),
        Phase::Running
    );
    ui.global::<Actions>().invoke_pause_ride();
    assert!(!ui.get_ride_auto_paused());
    coast(160, 10);
    assert_eq!(ui.get_ride_phase(), 2, "The rider's pause waits for Resume");
    ui.global::<Actions>().invoke_resume_ride();
    assert_eq!(ui.get_ride_phase(), 1);
    coast(160, 11);
    tick(ui, &mut state.borrow_mut(), t1 + Duration::from_secs(17));
    assert_eq!(ui.get_ride_phase(), 1, "A dropout keeps the clock running");
    tick(ui, &mut state.borrow_mut(), t1 + Duration::from_secs(41));
    assert_eq!(ui.get_ride_phase(), 1, "Still within half a minute");
    tick(ui, &mut state.borrow_mut(), t1 + Duration::from_secs(42));
    assert_eq!(ui.get_ride_phase(), 2, "Half a minute without any reading");
    assert!(ui.get_ride_auto_paused());
    ui.global::<Actions>().invoke_resume_ride();
    assert_eq!(ui.get_ride_phase(), 1);
    // Losing the trainer stops the count until the next trainer's first watts.
    disconnected(ui, &mut state.borrow_mut(), 0);
    connected(ui, &mut state.borrow_mut(), &devices[0], 0, true);
    tick(ui, &mut state.borrow_mut(), t1 + Duration::from_secs(60));
    assert_eq!(
        ui.get_ride_phase(),
        1,
        "No watts seen from this trainer yet"
    );
    assert!(captured.try_recv().is_err(), "ERG is off: nothing sent");
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_screen(), 2, "Back is refused mid-ride");
    ui.global::<Actions>().invoke_finish_ride();
    assert_eq!(
        ui.get_leave_guard(),
        4,
        "Finish asks before ending the ride"
    );
    assert_eq!(ui.get_ride_phase(), 1, "Asking alone finishes nothing");
    assert_eq!(ui.get_ride_save_state(), 0);
    ui.global::<Actions>().invoke_keep_riding();
    assert_eq!(ui.get_leave_guard(), 0);
    assert_eq!(ui.get_ride_phase(), 1, "Declining keeps the ride running");
    assert!(
        !ui.get_ride_erg_enabled(),
        "Declining leaves control as it was"
    );
    ui.global::<Actions>().invoke_pause_ride();
    ui.global::<Actions>().invoke_finish_ride();
    assert_eq!(ui.get_leave_guard(), 4, "Finish asks while paused too");
    ui.global::<Actions>().invoke_keep_riding();
    assert_eq!(ui.get_ride_phase(), 2, "Declining keeps the pause");
    assert!(!ui.get_ride_auto_paused());
    ui.global::<Actions>().invoke_resume_ride();
    ui.global::<Actions>().invoke_finish_ride();
    assert_eq!(ui.get_leave_guard(), 4);
    ui.global::<Actions>().invoke_finish_and_stay();
    assert_eq!(ui.get_leave_guard(), 0);
    assert_eq!(
        ui.get_ride_save_state(),
        3,
        "Finishing queues a background export"
    );
    assert!(ui.get_ride_unsaved(), "Saving protects the in-memory ride");
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_screen(), 2, "Cannot dismiss a pending export");
    settle_save(ui, state);
    assert_eq!(ui.get_ride_phase(), 3);
    assert!(!ui.get_ride_erg_enabled(), "Finishing leaves control off");
    assert_eq!(ui.get_ride_erg_state(), 0);
    assert!(
        captured.try_recv().is_err(),
        "Already released: nothing more to send"
    );
    assert!(ui.get_ride_workout_complete(), "The summary says completed");
    assert_eq!(ui.get_ride_save_state(), 1, "Saved on the first try");
    assert_eq!(ui.get_ride_folder(), directory.display().to_string());
    assert_eq!(ui.get_ride_activity_name(), "VO2 max 5 × 3");
    assert!(
        state
            .borrow()
            .ride
            .as_ref()
            .unwrap()
            .ride
            .recording()
            .saved()
    );
    assert!(directory.join("ride.fit").exists() && directory.join("ride.json").exists());
    let fit = fs::read(directory.join("ride.fit")).unwrap();
    ui.global::<Actions>().invoke_finish_ride();
    settle_save(ui, state);
    ui.global::<Actions>().invoke_retry_save();
    settle_save(ui, state);
    assert_eq!(ui.get_ride_phase(), 3);
    assert_eq!(
        fs::read(directory.join("ride.fit")).unwrap(),
        fit,
        "Finishing again rewrites nothing"
    );
    assert!(!ui.get_ride_unsaved() && !ui.get_ride_uploading());
    assert!(ui.get_ride_present(), "A saved ride stays accessible");
    ui.global::<Actions>().invoke_navigate(0);
    assert!(ui.get_ride_present());
    ui.global::<Actions>().invoke_navigate(2);
    assert_eq!(ui.get_ride_phase(), 3);
    assert_eq!(ui.get_ride_activity_name(), "VO2 max 5 × 3");
    assert_eq!(ui.get_ride_save_state(), 1);

    // Uploading needs the account that started the ride; without one nothing is sent.
    ui.global::<Actions>().invoke_upload_ride();
    assert_eq!(ui.get_ride_upload_state(), 5);
    assert_eq!(ui.get_ride_upload_error(), 1, "No session: sign in again");
    assert!(ui.get_ride_upload_submitted());
    assert!(
        !directory.join("upload.json").exists(),
        "No intent is written without an account"
    );
    // The expired state offers a sign-in from the card. No browser is opened here: cancelling
    // goes through the real callback, and the sign-in outcomes go through the helper the
    // handler uses, with made-up accounts that never reach a server.
    ui.set_signing_in(true);
    ui.global::<Actions>().invoke_cancel_sign_in();
    assert!(!ui.get_signing_in());
    assert_eq!(
        ui.get_auth_notice(),
        1,
        "Cancelling is reported on the card"
    );
    assert_eq!(ui.get_ride_upload_state(), 5);
    assert_eq!(ui.get_ride_upload_error(), 1, "Still waiting for a sign-in");
    assert_eq!(ui.get_ride_activity_name(), "VO2 max 5 × 3");
    assert!(state.borrow().ride.is_some(), "Cancelling keeps the ride");
    let other = ("https://undertrained.invalid/".to_owned(), 8);
    ui.global::<Actions>().invoke_navigate(1);
    assert_eq!(
        ride_on_sign_in(ui, &mut state.borrow_mut(), &owner),
        RideOnSignIn::Kept
    );
    assert_eq!(ui.get_screen(), 2, "The same account returns to its ride");
    assert_eq!(ui.get_ride_upload_state(), 0, "The upload action is back");
    assert_eq!(ui.get_ride_upload_error(), 0);
    assert!(!ui.get_ride_upload_retry());
    assert_eq!(ui.get_ride_phase(), 3);
    assert_eq!(ui.get_ride_save_state(), 1);
    assert_eq!(
        ui.get_ride_activity_name(),
        "VO2 max 5 × 3",
        "The title survives the sign-in"
    );
    assert!(
        state
            .borrow()
            .ride
            .as_ref()
            .unwrap()
            .ride
            .recording()
            .saved()
    );
    // Actionable again: the click reaches the account check, and nothing is sent on its own.
    ui.global::<Actions>().invoke_upload_ride();
    assert_eq!(ui.get_ride_upload_state(), 5);
    assert_eq!(
        ui.get_ride_upload_error(),
        1,
        "No session in the smoke test: refused again, never sent"
    );
    assert!(!directory.join("upload.json").exists());
    // Another account never gets the ride: refused while it is at stake, let go once saved.
    ui.set_ride_upload_state(1);
    assert_eq!(
        ride_on_sign_in(ui, &mut state.borrow_mut(), &other),
        RideOnSignIn::Refused
    );
    assert!(state.borrow().ride.is_some(), "A ride at stake wins");
    assert_eq!(ui.get_ride_upload_state(), 1, "Nothing about it changed");
    ui.set_ride_upload_state(5);
    ui.set_ride_upload_error(1);
    assert_eq!(
        ride_on_sign_in(ui, &mut state.borrow_mut(), &other),
        RideOnSignIn::Dropped
    );
    assert!(
        state.borrow().ride.is_none(),
        "Another account lets the saved ride go"
    );
    assert_eq!(ui.get_screen(), 0);
    assert_eq!(ui.get_ride_upload_state(), 0);
    assert!(ui.get_ride_activity_name().is_empty());
    assert!(directory.join("ride.fit").exists(), "Its files stay");
    assert_eq!(
        ride_on_sign_in(ui, &mut state.borrow_mut(), &owner),
        RideOnSignIn::Absent
    );
    ui.set_auth_notice(0);
    ui.global::<Actions>().invoke_close_training();
    assert_eq!(ui.get_screen(), 1);
    assert!(state.borrow().ride.is_none());
    assert!(
        directory.join("ride.fit").exists(),
        "Leaving keeps the files"
    );
    fs::remove_dir_all(root).unwrap();
    assert!(!root.exists());

    // A partial BLE update must not keep the other displayed field fresh.
    let stamp = Instant::now();
    bluetooth_sample(
        &mut state.borrow_mut(),
        0,
        Reading {
            power: Some(200),
            cadence: Some(90.0),
            heart_rate: None,
        },
        stamp,
    );
    bluetooth_sample(
        &mut state.borrow_mut(),
        0,
        Reading {
            power: Some(205),
            ..Default::default()
        },
        stamp + Duration::from_secs(6),
    );
    crate::refresh_device_readings(ui, &state.borrow(), stamp + Duration::from_secs(6));
    assert_eq!(ui.get_power(), "205");
    assert_eq!(
        ui.get_cadence(),
        "—",
        "Cadence expires while power keeps arriving"
    );
    ui.set_setup_saved(true);
    disconnected(ui, &mut state.borrow_mut(), 0);
    assert!(!ui.get_trainer_connected());
    assert!(
        ui.get_hr_connected(),
        "Disconnecting the trainer must preserve the strap"
    );
    assert_eq!(ui.get_power(), "—");
    assert!(
        !ui.get_setup_saved(),
        "Changing a device invalidates the saved confirmation"
    );
    ui.set_picker_open(true);
    ui.global::<Actions>().invoke_close_picker();
    assert!(!ui.get_picker_open());
    // Escape still dismisses a dialog once Tab has moved focus onto one of its buttons.
    ui.set_picker_open(true);
    press(ui, Key::Tab);
    press(ui, Key::Escape);
    assert!(
        !ui.get_picker_open(),
        "Escape closes the picker from its buttons"
    );

    reset_session_ui(ui, &mut state.borrow_mut());
    assert!(!ui.get_logged_in());
    assert!(!ui.get_hr_connected());
    assert_eq!(ui.get_heart_rate(), "—");
    assert_eq!(ui.get_workouts_total(), 0, "Sign-out empties the library");
    assert!(
        state.borrow().selected_workout.is_none(),
        "Sign-out clears the selection"
    );
    assert!(
        ui.get_selected_workout().id.is_empty(),
        "Sign-out clears the preview data"
    );
    assert_eq!(ui.get_screen(), 0);
    println!(
        "Native UI smoke test passed: languages, discovery rows, pairing presentation, workouts, ride screen and guards, guided workout with ERG control, sign-in with a saved ride, navigation, reset."
    );
}
