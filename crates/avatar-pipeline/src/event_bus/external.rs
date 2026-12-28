use super::{
    PipelineTopic,
    core::{EventBus, Mailbox},
};
use std::{collections::BTreeSet, future::poll_fn, sync::Arc, task::Poll};

/// Each subscriber has a separate, bounded coalescing mailbox. Dropping it
/// unsubscribes automatically; dropping the controller bus ends async waits.
pub struct EventSubscription {
    mailbox: Arc<Mailbox>,
}

impl EventBus {
    pub(crate) fn subscribe(&self, topics: &[PipelineTopic]) -> EventSubscription {
        let mailbox = Arc::new(Mailbox::new(topics));
        self.register(&mailbox);
        EventSubscription { mailbox }
    }
}

impl EventSubscription {
    /// Drain only the changed topics that this component subscribed to.
    pub fn try_take(&mut self) -> BTreeSet<PipelineTopic> {
        let mut pending = self
            .mailbox
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        pending.waker = None;
        std::mem::take(&mut pending.topics)
    }

    /// Executor-agnostic wait; no polling timer or background worker per subscriber.
    /// Returns None after the bus closes and all pending notifications are drained.
    pub async fn changed(&mut self) -> Option<BTreeSet<PipelineTopic>> {
        poll_fn(|cx| {
            let mut pending = self
                .mailbox
                .pending
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            if !pending.topics.is_empty() {
                pending.waker = None;
                Poll::Ready(Some(std::mem::take(&mut pending.topics)))
            } else if pending.closed {
                Poll::Ready(None)
            } else {
                pending.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        })
        .await
    }
}
