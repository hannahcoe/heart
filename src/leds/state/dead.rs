use embassy_time::Instant;

use crate::{
    leds::{Leds, color::Color, state::StateUpdate},
    update::Update,
};

#[derive(Default)]
pub struct Dead {}

impl Dead {
    const DEAD_COLOR: Color = Color { r: 255, g: 0, b: 0 };
}

impl StateUpdate for Dead {
    fn update(&mut self, _update: Option<Update>, leds: &mut Leds) -> Instant {
        leds.set_all(Self::DEAD_COLOR);

        Instant::MAX
    }
}
