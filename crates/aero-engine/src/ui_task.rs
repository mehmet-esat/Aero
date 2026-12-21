use cef::*;
use std::sync::{Arc, Mutex};

type Job = Box<dyn FnOnce() + Send + 'static>;

wrap_task! {
    struct UiJob {
        job: Arc<Mutex<Option<Job>>>,
    }

    impl Task {
        fn execute(&self) {
            if let Some(job) = self.job.lock().ok().and_then(|mut j| j.take()) {
                job();
            }
        }
    }
}

/// Runs `f` on the CEF UI thread: immediately if already there, else posted.
pub fn on_ui(f: impl FnOnce() + Send + 'static) {
    if currently_on(ThreadId::UI) != 0 {
        f();
        return;
    }
    let mut task = UiJob::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_task(ThreadId::UI, Some(&mut task));
}

/// Always posts `f` to the CEF UI thread, even when already on it, so it runs
/// after the current callback returns.
pub fn post_ui(f: impl FnOnce() + Send + 'static) {
    let mut task = UiJob::new(Arc::new(Mutex::new(Some(Box::new(f)))));
    post_task(ThreadId::UI, Some(&mut task));
}
