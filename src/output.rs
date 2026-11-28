use embassy_futures::select::select;
use embassy_time::{Duration, Instant, Timer};

use crate::cardiac_model::generator::{Dropout, Heartbeat};

const PULSE_LENGTH: Duration = Duration::from_millis(70);
const PULSE_DETECT_SAMPLE_FREQUENCY: Duration = Duration::from_millis(1);
const PULSE_SETTLE_TIME: Duration = Duration::from_millis(10);
const PULSE_SAMPLE_TIME: Duration = Duration::from_millis(20);
const PULSE_SAMPLE_COUNT: u8 = 100;
// pulse thresholds with hysteresis
const PULSE_THRESHOLD_RISING: u16 = (5 * u16::MAX as u32 / 100) as u16; // 5 %
const PULSE_THRESHOLD_FALLING: u16 = (3 * u16::MAX as u32 / 100) as u16; // 3 %
const MAX_EXTERNAL_DELAY: Duration = Duration::from_millis(110);

#[derive(Debug, Clone, Copy, defmt::Format)]
pub enum Death {
    UnnecessaryPulse { time: Instant, value: u16 },
    TooLate,
    TooLong,
    WrongAmplitude(u16),
    OldAge,
}

#[derive(Clone, Copy, Debug, defmt::Format)]
pub struct BeatContext {
    pub expected_at: Instant,
    pub amplitude: u8,
    pub output: bool,
}

#[derive(Clone, Copy, Debug, defmt::Format)]
pub enum SimulationEvent {
    DropoutExpected {
        dropout_at: Instant,
        expected_at: Instant,
        amplitude: u8,
    },
    PacemakerAccepted {
        time: Instant,
        dropout_at: Instant,
        expected_at: Instant,
        expected_amplitude: u8,
        amplitude: u16,
    },
    Shutdown {
        death: Death,
        beat: Option<BeatContext>,
    },
}

pub async fn simulate_heart(
    input: impl AsyncFnMut() -> u16,
    output: impl FnMut(u8),
    max_difference: u16,
    heartbeat_generator: impl Iterator<Item = Heartbeat>,
    dropout_generator: impl Iterator<Item = Dropout>,
    logger: impl FnMut(Duration, u8, bool),
) -> Death {
    simulate_heart_with_events(
        input,
        output,
        max_difference,
        heartbeat_generator,
        dropout_generator,
        logger,
        |_| {},
    )
    .await
}

pub async fn simulate_heart_with_events(
    mut input: impl AsyncFnMut() -> u16,
    mut output: impl FnMut(u8),
    max_difference: u16,
    heartbeat_generator: impl Iterator<Item = Heartbeat>,
    dropout_generator: impl Iterator<Item = Dropout>,
    mut logger: impl FnMut(Duration, u8, bool),
    mut event_logger: impl FnMut(SimulationEvent),
) -> Death {
    for (heartbeat, dropout) in heartbeat_generator.zip(dropout_generator) {
        let is_heartbeat = matches!(dropout, Dropout::Beat);
        logger(
            heartbeat
                .next_beat
                .saturating_duration_since(Instant::now()),
            heartbeat.amplitude,
            is_heartbeat,
        );
        match dropout {
            Dropout::Beat => {
                // do beat
                output(heartbeat.amplitude);

                // no pulse during beat
                if let Some((time, value)) = wait_for_pulse_until(
                    &mut input,
                    detect_rising_edge,
                    PULSE_DETECT_SAMPLE_FREQUENCY,
                    Instant::now() + PULSE_LENGTH,
                )
                .await
                {
                    output(0); // die
                    let death = Death::UnnecessaryPulse { time, value };
                    event_logger(SimulationEvent::Shutdown {
                        death,
                        beat: Some(BeatContext {
                            expected_at: heartbeat.next_beat,
                            amplitude: heartbeat.amplitude,
                            output: true,
                        }),
                    });
                    return death;
                }

                output(0);
            }
            Dropout::DontBeat => {
                let dropout_at = Instant::now();
                event_logger(SimulationEvent::DropoutExpected {
                    dropout_at,
                    expected_at: heartbeat.next_beat,
                    amplitude: heartbeat.amplitude,
                });

                // wait for pulse rising edge from outside
                let Some((time, _)) = wait_for_pulse_until(
                    &mut input,
                    detect_rising_edge,
                    PULSE_DETECT_SAMPLE_FREQUENCY,
                    Instant::now() + MAX_EXTERNAL_DELAY,
                )
                .await
                else {
                    // did not detect rising edge
                    let death = Death::TooLate;
                    event_logger(SimulationEvent::Shutdown {
                        death,
                        beat: Some(BeatContext {
                            expected_at: heartbeat.next_beat,
                            amplitude: heartbeat.amplitude,
                            output: false,
                        }),
                    });
                    return death;
                };

                // wait for pulse to settle (due to low-pass)
                Timer::after(PULSE_SETTLE_TIME).await;
                // collect multiple samples over a duration to average jitter (due to PWM-generated signal of possibly low frequency)
                let value = average_over(&mut input, PULSE_SAMPLE_TIME, PULSE_SAMPLE_COUNT).await;
                if value.abs_diff((heartbeat.amplitude as u16) << 8) >= max_difference {
                    let death = Death::WrongAmplitude(value);
                    event_logger(SimulationEvent::Shutdown {
                        death,
                        beat: Some(BeatContext {
                            expected_at: heartbeat.next_beat,
                            amplitude: heartbeat.amplitude,
                            output: false,
                        }),
                    });
                    return death;
                }

                // wait for pulse end (at most until next pulse)
                if wait_for_pulse_until(
                    &mut input,
                    detect_falling_edge,
                    PULSE_DETECT_SAMPLE_FREQUENCY,
                    heartbeat.next_beat,
                )
                .await
                .is_none()
                {
                    // pulse lasted until next beat
                    let death = Death::TooLong;
                    event_logger(SimulationEvent::Shutdown {
                        death,
                        beat: Some(BeatContext {
                            expected_at: heartbeat.next_beat,
                            amplitude: heartbeat.amplitude,
                            output: false,
                        }),
                    });
                    return death;
                }

                event_logger(SimulationEvent::PacemakerAccepted {
                    time,
                    dropout_at,
                    expected_at: heartbeat.next_beat,
                    expected_amplitude: heartbeat.amplitude,
                    amplitude: value,
                });
            }
        }

        // wait until next beat; ensure no pulse is coming
        if let Some((time, value)) = wait_for_pulse_until(
            &mut input,
            detect_rising_edge,
            PULSE_DETECT_SAMPLE_FREQUENCY,
            heartbeat.next_beat,
        )
        .await
        {
            let death = Death::UnnecessaryPulse { time, value };
            event_logger(SimulationEvent::Shutdown {
                death,
                beat: Some(BeatContext {
                    expected_at: heartbeat.next_beat,
                    amplitude: heartbeat.amplitude,
                    output: is_heartbeat,
                }),
            });
            return death;
        }
    }

    // No new heartbeat to generate
    let death = Death::OldAge;
    event_logger(SimulationEvent::Shutdown { death, beat: None });
    death
}

pub async fn wait_for_pulse_until(
    read_fn: &mut impl AsyncFnMut() -> u16,
    mut pulse_detection: impl FnMut(u16) -> bool,
    sample_interval: Duration,
    timeout: Instant,
) -> Option<(Instant, u16)> {
    use embassy_futures::select::Either::*;
    loop {
        let next = Timer::after(sample_interval);
        match select(Timer::at(timeout), read_fn()).await {
            First(()) => return None,
            Second(_) if Instant::now() >= timeout => return None,
            Second(adc_value) if pulse_detection(adc_value) => {
                return Some((Instant::now(), adc_value));
            }
            Second(_) => {}
        };
        next.await;
    }
}

pub async fn average_over(
    read_fn: &mut impl AsyncFnMut() -> u16,
    duration: Duration,
    samples: u8,
) -> u16 {
    let interval = duration / samples as u32;
    let start = Instant::now();
    let mut sum = 0u32;
    for i in 0..samples {
        Timer::at(start + (i as u32 * interval)).await;
        sum += read_fn().await as u32;
    }
    (sum / samples as u32) as u16
}

fn detect_rising_edge(v: u16) -> bool {
    v > PULSE_THRESHOLD_RISING
}

fn detect_falling_edge(v: u16) -> bool {
    v < PULSE_THRESHOLD_FALLING
}
