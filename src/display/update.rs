use embassy_time::Instant;

use crate::output::Death;

#[derive(Clone, Copy)]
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

pub mod channel {
    use embassy_sync::{
        blocking_mutex::raw::CriticalSectionRawMutex,
        pubsub::{ImmediatePublisher, PubSubChannel, Publisher, Subscriber},
    };

    use crate::display::Update;

    const CAPACITY: usize = 2;
    const PUBLISHERS: usize = 0;
    const SUBSCRIBERS: usize = 1;

    pub type UpdateChannel =
        PubSubChannel<CriticalSectionRawMutex, Update, CAPACITY, SUBSCRIBERS, PUBLISHERS>;
    pub type UpdateChannelPublisher =
        Publisher<'static, CriticalSectionRawMutex, Update, CAPACITY, SUBSCRIBERS, PUBLISHERS>;
    pub type UpdateChannelImmediatePublisher = ImmediatePublisher<
        'static,
        CriticalSectionRawMutex,
        Update,
        CAPACITY,
        PUBLISHERS,
        SUBSCRIBERS,
    >;
    pub type UpdateChannelSubscriber =
        Subscriber<'static, CriticalSectionRawMutex, Update, CAPACITY, SUBSCRIBERS, PUBLISHERS>;

    pub static UPDATE_CHANNEL: UpdateChannel = UpdateChannel::new();
}
