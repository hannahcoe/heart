use core::ops::{Deref, DerefMut};

use esp_hal::rmt;

use crate::{
    leds::{
        color::Color,
        driver::{LedDriver, ToBytes, min_buffer_size},
        state::{State, StateUpdate},
    },
    update::{AsyncFallibleUpdatable, Update, repeatedly_update_async_fallible},
};

pub mod color;
pub mod driver;
mod state;

#[derive(Default)]
pub struct Leds([Color; Self::NUM]);

impl Leds {
    const NUM: usize = 2;

    pub fn modify(&mut self, f: impl Fn(&mut Color)) {
        self.0.iter_mut().for_each(f);
    }

    pub fn set_all(&mut self, color: Color) {
        self.modify(|led| *led = color);
    }
}

impl Deref for Leds {
    type Target = [Color; Self::NUM];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Leds {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

pub struct LedManager<O: ToBytes<Color>> {
    driver: LedDriver<O>,
    leds: Leds,
    state: State,
}

impl<O: ToBytes<Color>> LedManager<O> {
    pub fn new(driver: LedDriver<O>) -> Self {
        Self {
            leds: Default::default(),
            driver,
            state: Default::default(),
        }
    }

    pub async fn start(&mut self) -> Result<(), rmt::Error> {
        repeatedly_update_async_fallible(self).await
    }
}

impl<O: ToBytes<Color>> AsyncFallibleUpdatable for LedManager<O> {
    type Error = rmt::Error;

    async fn update(
        &mut self,
        value: Option<Update>,
    ) -> Result<embassy_time::Instant, Self::Error> {
        self.state.state_update(&value);

        let next_time = self.state.update(value, &mut self.leds);

        self.driver
            .send_colors::<{ min_buffer_size(Leds::NUM) }>(&*self.leds)
            .await?;

        Ok(next_time)
    }
}
