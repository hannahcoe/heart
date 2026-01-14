use embassy_time::{Duration, Instant};

pub struct Heartbeat {
    /// Time the next beat should happen at
    pub next_beat: Instant,
    /// Amplitude as fraction of 5V (0 - 255 ≙ 0V to 5V)
    pub amplitude: u8,
}

pub struct HeartbeatGenerator {
    next_beat: Instant,
    period: Duration,
    amplitude: u8,
}

impl HeartbeatGenerator {
    pub fn new(start: Instant) -> Self {
        Self {
            next_beat: start,
            period: Duration::from_millis(800), // TODO
            amplitude: 180,
        }
    }

    pub fn default() -> Self {
        Self {
            next_beat: Instant::now(),
            period: Duration::from_millis(800), // TODO
            amplitude: 180,
        }
    }
}

pub enum Dropout {
    Beat,
    DontBeat,
}

#[derive(Default)]
pub struct DropoutGenerator {
    counter: u32,
    drop_every: u32,
}

impl Iterator for HeartbeatGenerator {
    type Item = Heartbeat;

    fn next(&mut self) -> Option<Self::Item> {
        let beat_time = self.next_beat;

        self.next_beat += self.period;

        let amplitude = self.amplitude;

        Some(Heartbeat {
            next_beat: beat_time,
            amplitude,
        })
    }
}

impl Iterator for DropoutGenerator {
    type Item = Dropout;

    fn next(&mut self) -> Option<Self::Item> {
        self.counter += 1;

        if self.drop_every != 0 && self.counter % self.drop_every == 0 {
            Some(Dropout::DontBeat)
        } else {
            Some(Dropout::Beat)
        }
    }
}
