use embassy_time::Instant;

use crate::{
    leds::{
        Leds,
        state::{boot::Boot, dead::Dead, normal::Normal},
    },
    update::Update,
};

mod boot;
mod dead;
mod normal;

pub enum State {
    Boot(Boot),
    Normal(Normal),
    Dead(Dead),
}

impl State {
    pub fn state_update(&mut self, update: &Option<Update>) {
        let Some(update) = update else {
            return;
        };

        *self = match (&self, update) {
            (_, Update::Death(_)) => State::Dead(Default::default()),
            (Self::Boot(_), _) => State::Normal(Default::default()),
            _ => return,
        };
    }
}

impl Default for State {
    fn default() -> Self {
        Self::Boot(Default::default())
    }
}

pub trait StateUpdate {
    fn update(&mut self, update: Option<Update>, leds: &mut Leds) -> Instant;
}

impl StateUpdate for State {
    fn update(&mut self, update: Option<Update>, leds: &mut Leds) -> Instant {
        match self {
            Self::Boot(b) => b.update(update, leds),
            Self::Normal(n) => n.update(update, leds),
            Self::Dead(d) => d.update(update, leds),
        }
    }
}
