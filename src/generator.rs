pub struct Heartbeat {
    /// Time the next beat should happen at
    pub next_beat: embassy_time::Instant,
    /// Amplitude as fraction of 5V (0 - 255 ≙ 0V to 5V)
    pub amplitude: u8,
}

#[derive(Default)]
pub struct HeartbeatGenerator {}

pub enum Dropout {
    Beat,
    DontBeat,
}

#[derive(Default)]
pub struct DropoutGenerator {}

impl Iterator for HeartbeatGenerator {
    type Item = Heartbeat;

    fn next(&mut self) -> Option<Self::Item> {
        todo!("TODO: Implement HeartbeatGenerator");
    }
}

impl Iterator for DropoutGenerator {
    type Item = Dropout;

    fn next(&mut self) -> Option<Self::Item> {
        todo!("TODO: Implement DropoutGenerator");
    }
}
