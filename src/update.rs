use embassy_futures::select::{Either, select};
use embassy_time::{Instant, Timer};

use crate::{output::Death, update::channel::UPDATE_CHANNEL};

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

pub trait AsyncFallibleUpdatable {
    type Error;

    fn update(
        &mut self,
        value: Option<Update>,
    ) -> impl Future<Output = Result<Instant, Self::Error>>;
}

pub async fn repeatedly_update_async_fallible<U: AsyncFallibleUpdatable>(
    updatable: &mut U,
) -> Result<(), U::Error> {
    let mut update_receiver = UPDATE_CHANNEL.subscriber().unwrap();
    let mut update_value = None;
    loop {
        let next_update = updatable.update(update_value.take()).await?;
        if let Either::Second(update) =
            select(Timer::at(next_update), update_receiver.next_message_pure()).await
        {
            update_value = Some(update);
        }
    }
}

pub mod channel {
    use embassy_sync::{
        blocking_mutex::raw::CriticalSectionRawMutex,
        pubsub::{ImmediatePublisher, PubSubChannel, Publisher, Subscriber},
    };

    use super::Update;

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
