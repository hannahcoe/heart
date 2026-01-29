use embassy_time::{Duration, Instant};

use crate::{
    leds::{Leds, color::Color, state::StateUpdate},
    update::Update,
};

#[derive(Default)]
pub struct Normal {}

impl Normal {
    const UPDATE_FREQUENCY: Duration = Duration::from_hz(30);
    const IDLE_UPDATE_DELTA: u8 = 10;

    const BEAT_COLOR: Color = Color { r: 0, g: 255, b: 0 };
    const NO_BEAT_COLOR: Color = Color {
        r: 127,
        g: 127,
        b: 0,
    };

    fn idle_step(&mut self, leds: &mut Leds) {
        // go towards default blue color
        leds.modify(|leds| {
            leds.r = leds.r.saturating_sub(Self::IDLE_UPDATE_DELTA);
            leds.g = leds.g.saturating_sub(Self::IDLE_UPDATE_DELTA);
            leds.b = leds.b.saturating_add(Self::IDLE_UPDATE_DELTA);
        });
    }
    fn receive_update(&mut self, leds: &mut Leds, update: Update) {
        if let Update::NewBeat {
            value: _,
            output,
            delta_ms: _,
        } = update
        {
            leds.set_all(if output {
                Self::BEAT_COLOR
            } else {
                Self::NO_BEAT_COLOR
            });
        }
    }
}

impl StateUpdate for Normal {
    fn update(&mut self, update: Option<Update>, leds: &mut Leds) -> Instant {
        if let Some(update) = update {
            self.receive_update(leds, update);
        } else {
            self.idle_step(leds);
        }

        Instant::now() + Self::UPDATE_FREQUENCY
    }
}
