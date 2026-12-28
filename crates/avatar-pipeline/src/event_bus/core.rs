use super::PipelineTopic;
use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex, Weak},
    task::Waker,
};

#[derive(Default)]
pub(super) struct Pending {
    pub(super) topics: BTreeSet<PipelineTopic>,
    pub(super) waker: Option<Waker>,
    pub(super) closed: bool,
}

pub(super) struct Mailbox {
    interests: BTreeSet<PipelineTopic>,
    pub(super) pending: Mutex<Pending>,
}

impl Mailbox {
    pub(super) fn new(topics: &[PipelineTopic]) -> Self {
        Self {
            interests: topics.iter().copied().collect(),
            pending: Mutex::default(),
        }
    }
}

#[derive(Default)]
pub(crate) struct EventBus {
    subscribers: Mutex<Vec<Weak<Mailbox>>>,
}

impl EventBus {
    pub(super) fn register(&self, mailbox: &Arc<Mailbox>) {
        let mut subscribers = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
        subscribers.retain(|item| item.strong_count() > 0);
        subscribers.push(Arc::downgrade(mailbox));
    }

    pub(crate) fn publish(&self, topics: &[PipelineTopic]) {
        if topics.is_empty() {
            return;
        }
        let mut wake = Vec::new();
        {
            let mut subscribers = self.subscribers.lock().unwrap_or_else(|e| e.into_inner());
            subscribers.retain(|item| {
                let Some(mailbox) = item.upgrade() else {
                    return false;
                };
                let mut pending = mailbox.pending.lock().unwrap_or_else(|e| e.into_inner());
                for topic in topics {
                    if mailbox.interests.contains(topic) {
                        pending.topics.insert(*topic);
                    }
                }
                if !pending.topics.is_empty() {
                    if let Some(waker) = pending.waker.take() {
                        wake.push(waker);
                    }
                }
                true
            });
        }
        // Do not execute subscribers or wake executors while holding bus locks.
        for waker in wake {
            waker.wake();
        }
    }
}

impl Drop for EventBus {
    fn drop(&mut self) {
        let subscribers = self
            .subscribers
            .get_mut()
            .unwrap_or_else(|e| e.into_inner());
        let mut wake = Vec::new();
        for subscriber in subscribers.drain(..) {
            if let Some(mailbox) = subscriber.upgrade() {
                let mut pending = mailbox.pending.lock().unwrap_or_else(|e| e.into_inner());
                pending.closed = true;
                if let Some(waker) = pending.waker.take() {
                    wake.push(waker);
                }
            }
        }
        for waker in wake {
            waker.wake();
        }
    }
}
