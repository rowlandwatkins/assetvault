//! One pending snapshot per player. The channel carries only a wakeup, not pixels.
use super::VideoUpdate;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;

type Slot = Arc<Mutex<Option<VideoUpdate>>>;

pub(super) struct Sender {
    pending: Slot,
    wake: mpsc::Sender<()>,
}

pub(crate) struct Updates {
    pending: Slot,
    ready: mpsc::Receiver<()>,
}

pub(super) fn channel() -> (Sender, Updates) {
    let pending = Slot::default();
    let (wake, ready) = mpsc::channel(1);
    (
        Sender {
            pending: pending.clone(),
            wake,
        },
        Updates { pending, ready },
    )
}

impl Sender {
    pub fn publish(&self, mut update: VideoUpdate) {
        let mut slot = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(previous) = slot.as_mut() {
            // A heartbeat must not erase the last decoded frame or an error
            // that GPUI has not consumed. An unread notification already exists.
            if update.frame.is_none() {
                update.frame = previous.frame.take();
            }
            if update.error.is_none() {
                update.error = previous.error.take();
            }
            let discarded = slot.replace(update);
            drop(slot);
            drop(discarded);
        } else {
            *slot = Some(update);
            drop(slot);
            // Never wait for the UI: it may be joining this worker on close.
            let _ = self.wake.try_send(());
        }
    }
}

impl Updates {
    fn take(&self) -> Option<VideoUpdate> {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub(crate) async fn recv(&mut self) -> Option<VideoUpdate> {
        self.ready.recv().await?;
        self.take()
    }

    #[cfg(test)]
    pub(super) fn try_recv(&mut self) -> Option<VideoUpdate> {
        self.ready.try_recv().ok()?;
        self.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot(n: u8) -> VideoUpdate {
        VideoUpdate {
            frame: crate::render_image_from_rgba(1, 1, vec![n, 0, 0, 255]),
            time: f64::from(n),
            duration: 255.,
            paused: false,
            muted: false,
            ended: false,
            error: None,
        }
    }

    #[tokio::test]
    async fn stalled_view_retains_only_the_latest_frame_and_drains_before_close() {
        let (tx, mut rx) = channel();
        let mut last = std::sync::Weak::new();
        for n in 0..=255 {
            let update = snapshot(n);
            let current = Arc::downgrade(update.frame.as_ref().unwrap());
            tx.publish(update);
            assert!(last.upgrade().is_none());
            last = current;
        }
        drop(tx);
        let newest = rx.recv().await.unwrap();
        assert_eq!(newest.time, 255.);
        assert!(Arc::ptr_eq(
            newest.frame.as_ref().unwrap(),
            &last.upgrade().unwrap()
        ));
        assert!(rx.recv().await.is_none());
    }

    #[tokio::test]
    async fn concurrent_producer_delivers_final_state_without_a_backlog() {
        let (tx, mut rx) = channel();
        let producer = std::thread::spawn(move || {
            for n in 1..=10_000 {
                tx.publish(VideoUpdate {
                    frame: None,
                    time: n as f64,
                    duration: 10_000.,
                    paused: false,
                    muted: false,
                    ended: n == 10_000,
                    error: None,
                });
            }
        });
        let mut previous = 0.;
        while let Some(update) = rx.recv().await {
            assert!(update.time > previous);
            previous = update.time;
            assert_eq!(update.ended, previous == 10_000.);
        }
        producer.join().unwrap();
        assert_eq!(previous, 10_000.);
    }

    #[test]
    fn state_only_updates_keep_pending_pixels_and_errors_and_rearm() {
        let (tx, mut rx) = channel();
        tx.publish(snapshot(1));
        super::super::send_error(&tx, "decode failed");
        tx.publish(VideoUpdate {
            frame: None,
            ended: true,
            muted: true,
            ..snapshot(2)
        });
        let update = rx.try_recv().unwrap();
        assert!(update.frame.is_some() && update.ended && update.muted);
        assert_eq!(update.error.as_deref(), Some("decode failed"));
        assert!(rx.try_recv().is_none());
        tx.publish(VideoUpdate {
            frame: None,
            ..snapshot(3)
        });
        let update = rx.try_recv().unwrap();
        assert_eq!(update.time, 3.);
        assert!(update.frame.is_none() && update.error.is_none());
    }
}
