#![allow(clippy::expect_used, reason = "a job that never starts fails the test")]

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{Job, Workers};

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

const LIMIT: Duration = Duration::from_secs(20);

/// Jobs that report when they start and wait until the test lets them end.
struct Steps {
    workers: Workers,
    started: Receiver<&'static str>,
    start: Sender<&'static str>,
}

impl Steps {
    fn new(threads: usize) -> Self {
        let (start, started) = channel();
        Self {
            workers: Workers::new(threads),
            started,
            start,
        }
    }

    /// Queues a job; it ends once the returned sender is dropped.
    fn queue(&self, spawn: fn(&Workers, Job), name: &'static str) -> Sender<()> {
        let start = self.start.clone();
        let (end, ended) = channel();
        spawn(
            &self.workers,
            Box::new(move || {
                let _ = start.send(name);
                let _ = ended.recv();
            }),
        );
        end
    }

    fn next(&self) -> &'static str {
        self.started.recv_timeout(LIMIT).expect("a job starts")
    }
}

#[test]
fn a_check_does_not_wait_for_busy_threads_or_queued_renders() {
    let steps = Steps::new(1);
    let render = steps.queue(Workers::spawn, "render");
    assert_eq!(steps.next(), "render");
    let queued = steps.queue(Workers::spawn, "queued render");
    let check = steps.queue(Workers::spawn_check, "check");
    assert_eq!(steps.next(), "check");
    assert_eq!(steps.workers.queued(), 1);
    // Another check uses the same thread, which is the only one besides.
    let second = steps.queue(Workers::spawn_check, "second check");
    assert!(steps.started.try_recv().is_err());
    drop(check);
    assert_eq!(steps.next(), "second check");
    drop(render);
    assert_eq!(steps.next(), "queued render");
    drop((queued, second));
}

#[test]
fn queued_checks_do_not_hold_up_a_render() {
    let steps = Steps::new(1);
    let render = steps.queue(Workers::spawn, "render");
    assert_eq!(steps.next(), "render");
    let check = steps.queue(Workers::spawn_check, "check");
    assert_eq!(steps.next(), "check");
    let waiting =
        ["second check", "third check"].map(|name| steps.queue(Workers::spawn_check, name));
    let queued = steps.queue(Workers::spawn, "queued render");
    // The render thread takes the render first although the checks came before.
    drop(render);
    assert_eq!(steps.next(), "queued render");
    // Without a render, it takes the checks.
    drop(queued);
    assert_eq!(steps.next(), "second check");
    drop((check, waiting));
    assert_eq!(steps.next(), "third check");
}

#[test]
fn a_render_that_takes_the_thread_of_a_check_leaves_the_check_another() {
    // An idle thread is woken for the check, and the render can come first.
    // Then the check may not wait until the render has ended.
    for _ in 0..200 {
        let steps = Steps::new(1);
        drop(steps.queue(Workers::spawn, "warm up"));
        assert_eq!(steps.next(), "warm up");
        let check = steps.queue(Workers::spawn_check, "check");
        let render = steps.queue(Workers::spawn, "render");
        if steps.next() == "render" {
            assert_eq!(steps.next(), "check");
            drop(check);
        } else {
            drop(check);
            assert_eq!(steps.next(), "render");
        }
        drop(render);
    }
}

#[test]
fn threads_finish_the_queued_checks_before_they_exit() {
    let steps = Steps::new(1);
    let render = steps.queue(Workers::spawn, "render");
    assert_eq!(steps.next(), "render");
    let checks = ["check", "second check"].map(|name| steps.queue(Workers::spawn_check, name));
    let Steps {
        workers,
        started,
        start,
    } = steps;
    let shared = Arc::downgrade(&workers.shared);
    drop((workers, start));
    drop((render, checks));
    let mut names: Vec<_> = started.iter().collect();
    names.sort_unstable();
    assert_eq!(names, ["check", "second check"]);
    // Both threads end and release what they share.
    let end = Instant::now() + LIMIT;
    while shared.strong_count() > 0 {
        assert!(Instant::now() < end, "a thread did not exit");
        std::thread::yield_now();
    }
}
