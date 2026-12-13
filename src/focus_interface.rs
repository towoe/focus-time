use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;
use zbus::interface;

use crate::focus::Signal;
use crate::timer::Timer;

/// Represents the focus time with a timer and a channel for abort signals.
pub struct FocusTime {
    /// The timer for the focus session.
    pub timer: Arc<Mutex<Timer>>,
    /// A thread-safe optional sender for abort signals.
    pub tx: Arc<Mutex<Option<oneshot::Sender<Signal>>>>,
}

#[interface(name = "org.towoe.FocusTime")]
impl FocusTime {
    /// Retrieves the remaining time of the focus session as a formatted string.
    ///
    /// # Returns
    ///
    /// A `String` representing the remaining time in a fixed format.
    pub async fn get_remaining_time(&self) -> String {
        let timer = self.timer.lock().unwrap();
        timer.remaining_str_fixed_format()
    }

    /// Returns the remaining time of the focus session in whole seconds.
    pub async fn get_remaining_secs(&self) -> u64 {
        self.timer.lock().unwrap().remaining().as_secs()
    }

    /// Returns the full length of the focus session in whole seconds.
    pub async fn get_duration_secs(&self) -> u64 {
        self.timer.lock().unwrap().duration().as_secs()
    }

    /// Returns the remaining and full seconds and the pause state, read together.
    #[zbus(out_args("remaining_secs", "duration_secs", "paused"))]
    pub async fn get_status(&self) -> (u64, u64, bool) {
        let timer = self.timer.lock().unwrap();
        (
            timer.remaining().as_secs(),
            timer.duration().as_secs(),
            timer.is_paused(),
        )
    }

    /// Retrieves the current pause state of the timer.
    ///
    /// # Returns
    ///
    /// A `bool` indicating whether the timer is paused.
    pub async fn get_paused(&self) -> bool {
        let timer = self.timer.lock().unwrap();
        timer.is_paused()
    }

    /// Stops the focus timer by sending an abort signal.
    ///
    /// This method locks the mutex, takes the sender if available, and sends a `Signal::Remote`.
    pub async fn stop_timer(&self) {
        let mut tx_lock = self.tx.lock().unwrap();
        if let Some(tx) = tx_lock.take() {
            let _ = tx.send(Signal::Remote);
        }
    }

    /// Toggles the timer between paused and running states.
    ///
    /// This method sends a toggle pause signal through the channel.
    pub async fn toggle_pause(&self) {
        let mut tx_lock = self.tx.lock().unwrap();
        if let Some(tx) = tx_lock.take() {
            let _ = tx.send(Signal::TogglePause);
        }
    }
}
