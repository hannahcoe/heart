use crate::cardiac_model::generator::{Dropout, DropoutGenerator, HeartbeatGenerator};

#[embassy_executor::task]
async fn output_task() {
    let heartbeat_generator = HeartbeatGenerator::default();
    let dropout_generator = DropoutGenerator::default();

    for (heartbeat, dropout) in heartbeat_generator.zip(dropout_generator) {
        let _ = heartbeat; // TODO: <- use
        match dropout {
            Dropout::Beat => todo!("TODO: output heartbeat"),
            Dropout::DontBeat => todo!("TODO: wait for input"),
        }
    }
}
