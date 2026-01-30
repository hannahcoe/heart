use embassy_time::Instant;
use embedded_graphics::{Drawable, pixelcolor::BinaryColor, prelude::DrawTarget};

use crate::display::{
    Update,
    screen::{boot::BootScreen, graph::GraphScreen},
    update::Updatable,
};

mod boot;
mod graph;

pub enum Screen {
    Boot(BootScreen),
    Graph(GraphScreen),
}

impl Default for Screen {
    fn default() -> Self {
        Self::Boot(Default::default())
    }
}

impl Drawable for Screen {
    type Color = BinaryColor;
    type Output = ();
    fn draw<D>(&self, target: &mut D) -> Result<Self::Output, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        match self {
            Self::Boot(boot) => boot.draw(target),
            Self::Graph(graph) => graph.draw(target),
        }
    }
}

impl Updatable for Screen {
    fn update(&mut self, value: Option<Update>) -> Instant {
        let value = self.handle_state_transition(value);

        match self {
            Self::Boot(boot) => boot.update(value),
            Self::Graph(graph) => graph.update(value),
        }
    }
}

impl Screen {
    fn handle_state_transition(&mut self, value: Option<Update>) -> Option<Update> {
        if value.is_some() {
            if let Self::Graph(_) = self {
            } else {
                *self = Self::Graph(Default::default());
            };
        }
        value
    }
}
