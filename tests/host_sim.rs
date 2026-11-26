use core::cell::Cell;
use core::future::Future;
use core::task::{Context, Poll, Waker};

use embassy_time::{Duration, Instant, MockDriver};
use heart::{
    cardiac_model::{
        config::Stable,
        generator::{DropoutGenerator, HeartbeatGenerator},
    },
    output::{Death, SimulationEvent, simulate_heart, simulate_heart_with_events},
};

fn run_with_mock_time<F: Future>(future: F) -> F::Output {
    let driver = MockDriver::get();
    driver.reset();
    let mut future = Box::pin(future);
    let mut context = Context::from_waker(Waker::noop());

    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => driver.advance(Duration::from_micros(100)),
        }
    }
}

#[test]
fn host_mock_covers_first_beat_and_stable_dropout() {
    let mut outputs = Vec::new();
    let mut events = Vec::new();
    let quiet_death = run_with_mock_time(simulate_heart_with_events(
        async || 0,
        |value| outputs.push(value),
        0,
        HeartbeatGenerator::<Stable>::default().take(1),
        DropoutGenerator::new(0).take(1),
        |_, _, _| {},
        |event| events.push(event),
    ));

    assert!(matches!(quiet_death, Death::OldAge));
    assert!(matches!(
        events[0],
        SimulationEvent::BeatPlanned { output: true, .. }
    ));
    assert!(matches!(
        events[1],
        SimulationEvent::Shutdown(Death::OldAge)
    ));
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[1], 0);

    outputs.clear();
    let unexpected_death = run_with_mock_time(simulate_heart(
        async || 3277,
        |value| outputs.push(value),
        0,
        HeartbeatGenerator::<Stable>::default(),
        DropoutGenerator::new(0),
        |_, _, _| {},
    ));

    assert!(matches!(
        unexpected_death,
        Death::UnnecessaryPulse { value: 3277, .. }
    ));
    assert_eq!(outputs.len(), 2);
    assert_eq!(outputs[1], 0);

    outputs.clear();
    let missing_pulse_death = run_with_mock_time(simulate_heart(
        async || 0,
        |value| outputs.push(value),
        1,
        HeartbeatGenerator::<Stable>::default().take(10),
        DropoutGenerator::new(10).take(10),
        |_, _, _| {},
    ));

    assert!(matches!(missing_pulse_death, Death::TooLate));

    outputs.clear();
    let dropout_due = Cell::new(false);
    let pulse_started = Cell::new(None);
    let paced_amplitude = (HeartbeatGenerator::<Stable>::default()
        .next()
        .unwrap()
        .amplitude as u16)
        << 8;
    let paced_death = run_with_mock_time(simulate_heart(
        async || {
            if !dropout_due.get() {
                return 0;
            }

            let now = Instant::now();
            let start = match pulse_started.get() {
                Some(start) => start,
                None => {
                    pulse_started.set(Some(now));
                    now
                }
            };
            if now.saturating_duration_since(start) < Duration::from_millis(60) {
                paced_amplitude
            } else {
                0
            }
        },
        |value| outputs.push(value),
        1,
        HeartbeatGenerator::<Stable>::default().take(10),
        DropoutGenerator::new(10).take(10),
        |_, _, is_heartbeat| {
            dropout_due.set(!is_heartbeat);
            if !is_heartbeat {
                pulse_started.set(None);
            }
        },
    ));

    assert!(matches!(paced_death, Death::OldAge), "{paced_death:?}");
    assert_eq!(outputs.len(), 18);
    assert!(
        outputs
            .chunks_exact(2)
            .all(|beat| beat[0] > 0 && beat[1] == 0)
    );
}
