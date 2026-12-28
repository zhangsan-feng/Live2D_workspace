//! One in-flight material per viewport, with on-demand wakeup and no render-thread waits.
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{self, Receiver, SyncSender, TryRecvError},
    },
};

pub(super) struct Stream<T> {
    requests: SyncSender<PathBuf>,
    ready: Receiver<T>,
    active: Option<PathBuf>,
    obsolete: bool,
}

impl<T: Send + 'static> Stream<T> {
    pub fn new(
        load: impl Fn(PathBuf) -> T + Send + 'static,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> std::io::Result<Self> {
        let (requests, jobs) = mpsc::sync_channel(1);
        let (results, ready) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("avatar-3d-material".into())
            .spawn(move || {
                while let Ok(path) = jobs.recv() {
                    let result =
                        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| load(path)));
                    let Ok(value) = result else {
                        drop(results);
                        wake();
                        return;
                    };
                    if results.send(value).is_err() {
                        break;
                    }
                    wake();
                }
            })?;
        Ok(Self {
            requests,
            ready,
            active: None,
            obsolete: false,
        })
    }
    pub fn active(&self) -> Option<&PathBuf> {
        self.active.as_ref().filter(|_| !self.obsolete)
    }
    pub fn invalidate(&mut self) {
        self.obsolete = true;
    }
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn start(&mut self, path: PathBuf) -> Result<(), ()> {
        if self.busy() {
            return Err(());
        }
        self.requests.try_send(path.clone()).map_err(|_| ())?;
        self.active = Some(path);
        self.obsolete = false;
        Ok(())
    }
    pub fn take(&mut self) -> Result<Option<(PathBuf, T)>, ()> {
        match self.ready.try_recv() {
            Ok(value) => {
                let path = self.active.take().expect("one result per active request");
                Ok((!self.obsolete).then_some((path, value)))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn stalled_loader_does_not_block_or_publish_stale_results() {
        let (entered, started) = mpsc::channel();
        let (resume, gate) = mpsc::channel();
        let (wake, frames) = mpsc::channel();
        let mut stream = Stream::new(
            move |path| {
                entered.send(std::thread::current().id()).unwrap();
                gate.recv_timeout(Duration::from_secs(5)).unwrap();
                path
            },
            Arc::new(move || {
                let _ = wake.send(());
            }),
        )
        .unwrap();
        let timeout = Duration::from_secs(5);
        stream.start("old".into()).unwrap();
        assert_ne!(
            started.recv_timeout(timeout).unwrap(),
            std::thread::current().id()
        );
        assert!(stream.take().unwrap().is_none());
        assert!(stream.start("duplicate".into()).is_err());
        stream.invalidate();
        assert!(stream.active().is_none());
        resume.send(()).unwrap();
        frames.recv_timeout(timeout).unwrap();
        assert!(stream.take().unwrap().is_none());
        assert!(!stream.busy());
        stream.start("new".into()).unwrap();
        resume.send(()).unwrap();
        frames.recv_timeout(timeout).unwrap();
        let (path, result) = stream.take().unwrap().unwrap();
        assert_eq!(path, PathBuf::from("new"));
        assert_eq!(path, result);
        assert!(frames.try_recv().is_err());
    }
}
