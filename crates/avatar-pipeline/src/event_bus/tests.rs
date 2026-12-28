use super::{EventBus, PipelineTopic::*};
use std::{
    future::Future,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Poll, Wake, Waker},
};

#[test]
fn independent_subscribers_filter_and_coalesce() {
    let bus = EventBus::default();
    let mut a = bus.subscribe(&[Parameters, Tracking]);
    let mut b = bus.subscribe(&[Parameters]);
    let mut c = bus.subscribe(&[Camera]);
    for _ in 0..1000 {
        bus.publish(&[Parameters, Tracking]);
    }
    assert_eq!(a.try_take(), [Parameters, Tracking].into_iter().collect());
    assert_eq!(b.try_take(), [Parameters].into_iter().collect());
    assert!(c.try_take().is_empty());
    assert!(a.try_take().is_empty());
    drop(b);
    bus.publish(&[Camera]);
    assert_eq!(c.try_take(), [Camera].into_iter().collect());
}

struct Counter(AtomicUsize);
impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn cross_thread_publish_wakes_async_subscriber() {
    let bus = Arc::new(EventBus::default());
    let mut sub = bus.subscribe(&[Scene]);
    let count = Arc::new(Counter(AtomicUsize::new(0)));
    let waker = Waker::from(count.clone());
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(sub.changed());
    assert!(future.as_mut().poll(&mut cx).is_pending());
    let producer = bus.clone();
    std::thread::spawn(move || producer.publish(&[Scene]))
        .join()
        .unwrap();
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    assert_eq!(
        future.as_mut().poll(&mut cx),
        Poll::Ready(Some([Scene].into_iter().collect()))
    );
}

#[test]
fn shutdown_wakes_subscription() {
    let bus = EventBus::default();
    let mut sub = bus.subscribe(&[Scene]);
    let count = Arc::new(Counter(AtomicUsize::new(0)));
    let waker = Waker::from(count.clone());
    let mut cx = Context::from_waker(&waker);
    let mut future = std::pin::pin!(sub.changed());
    assert!(future.as_mut().poll(&mut cx).is_pending());
    drop(bus);
    assert_eq!(count.0.load(Ordering::SeqCst), 1);
    assert_eq!(future.as_mut().poll(&mut cx), Poll::Ready(None));
}
