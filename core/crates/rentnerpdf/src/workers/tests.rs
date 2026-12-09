use std::sync::{Arc, Mutex, PoisonError};

use super::Workers;

#[test]
fn failed_starts_run_every_job_left_without_a_thread() {
    let workers = Workers::new(2);
    let ran = Arc::new(Mutex::new(Vec::new()));
    // Two callers queued a job each and counted a thread for it; then both
    // threads failed to start.
    {
        let mut state = workers.shared.lock();
        for name in ["first", "second"] {
            let ran = Arc::clone(&ran);
            state.queue.push_back(Box::new(move || {
                ran.lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(name);
            }));
        }
        state.threads = 2;
    }
    let ran_jobs = || ran.lock().unwrap_or_else(PoisonError::into_inner).clone();
    workers.start_failed();
    // The other caller's thread may still start and take both jobs.
    assert!(ran_jobs().is_empty());
    workers.start_failed();
    assert_eq!(ran_jobs(), ["first", "second"]);
    assert_eq!(workers.queued(), 0);
}
