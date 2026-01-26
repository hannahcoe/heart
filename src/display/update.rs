use embassy_time::Instant;

use crate::output::Death;

pub enum Update {
    NewBeat {
        value: u8,
        output: bool,
        delta_ms: u16,
    },
    Death(Death),
}

pub trait Updatable {
    fn update(&mut self, value: Option<Update>) -> Instant;
}
