//! Blocking tasks adapted to the desktop async executor.
use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
};

/// Zero-dependency background thread task awaitable on `nsh_core`'s async executor.
pub struct BlockingTask<T> {
    state: Arc<Mutex<(Option<T>, Option<Waker>)>>,
}

impl<T: Send + 'static> BlockingTask<T> {
    pub fn spawn(f: impl FnOnce() -> T + Send + 'static) -> Self {
        let state: Arc<Mutex<(Option<T>, Option<Waker>)>> = Arc::new(Mutex::new((None, None)));
        let worker_state = Arc::clone(&state);
        std::thread::spawn(move || {
            let result = f();
            if let Ok(mut guard) = worker_state.lock() {
                guard.0 = Some(result);
                if let Some(waker) = guard.1.take() {
                    waker.wake();
                }
            }
        });
        Self { state }
    }
}

impl<T> Future for BlockingTask<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let Ok(mut guard) = self.state.lock() else {
            return Poll::Pending;
        };
        if let Some(val) = guard.0.take() {
            Poll::Ready(val)
        } else {
            guard.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}
