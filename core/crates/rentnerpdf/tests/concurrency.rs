//! The engine's threads and cancellation (concurrency model): jobs of
//! `Engine::spawn` run on at most `threads` render threads in arrival order,
//! and a cancelled render stops at its next page or paragraph with
//! `ABORTED`, also while its paragraphs are shaped in parallel.

mod common;

use std::num::NonZeroUsize;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use common::{long_document, noto_sans_family};
use rentnerpdf::{
    CancelToken, Engine, EngineOptions, ErrorCode, InputFormat, RenderInput, Threads,
};

fn engine(threads: usize) -> Engine {
    Engine::new(EngineOptions {
        default_fonts: noto_sans_family(),
        threads: Threads::Count(NonZeroUsize::new(threads).expect("at least one thread")),
        ..EngineOptions::default()
    })
    .expect("valid fonts")
}

#[test]
fn a_cancelled_token_stops_a_render_before_it_starts() {
    let engine = engine(2);
    let token = CancelToken::new();
    token.cancel();
    let json = long_document(10);
    let input = RenderInput::new(json.as_bytes()).with_cancel(token.clone());
    assert_eq!(input.cancel_token(), Some(&token));
    let error = engine.render(input).expect_err("cancelled");
    assert_eq!(error.code(), ErrorCode::Aborted);
    assert_eq!(error.to_string(), "ABORTED: the render was aborted");

    let markup = RenderInput::markup(b"<rpdf-document><rpdf-page></rpdf-page></rpdf-document>")
        .with_cancel(token);
    assert_eq!(markup.format(), InputFormat::Markup);
    let error = engine.render(markup).expect_err("cancelled");
    assert_eq!(error.code(), ErrorCode::Aborted);
    // A token that is never cancelled changes nothing.
    let json = long_document(10);
    let plain = engine.render(&json).expect("renders");
    let with_token = engine
        .render(RenderInput::new(json.as_bytes()).with_cancel(CancelToken::new()))
        .expect("renders");
    assert!(plain == with_token);
}

#[test]
fn cancelling_stops_a_long_render_at_the_next_paragraph_or_page() {
    // About 300 pages: far longer than the delay, also in release builds.
    let json = long_document(12_000);
    for threads in [1, 4] {
        let engine = engine(threads);
        let started = Instant::now();
        let token = CancelToken::new();
        let canceller = token.clone();
        let (result, stopped) = std::thread::scope(|scope| {
            let cancelled_at = scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(100));
                canceller.cancel();
                Instant::now()
            });
            let result = engine.render(RenderInput::new(json.as_bytes()).with_cancel(token));
            let stopped = Instant::now();
            (
                result,
                stopped.saturating_duration_since(cancelled_at.join().expect("thread")),
            )
        });
        let error = result.expect_err("cancelled before the end");
        assert_eq!(error.code(), ErrorCode::Aborted, "{threads} threads");
        // Checks run for every paragraph and page; between them lies at most
        // one sizing pass of the document.
        assert!(
            stopped < Duration::from_secs(2),
            "{threads} threads: the render ran {stopped:?} after the cancellation"
        );
        assert!(started.elapsed() > Duration::from_millis(100));
        // Nothing keeps running: the engine is idle and renders again.
        assert_eq!(engine.stats().renders_active, 0);
        assert!(engine.render(&long_document(5)).is_ok());
    }
}

#[test]
fn spawned_jobs_run_on_at_most_threads_render_threads() {
    let engine = Arc::new(engine(2));
    let running = Arc::new(AtomicUsize::new(0));
    let most = Arc::new(AtomicUsize::new(0));
    let (sender, receiver) = mpsc::channel();
    for index in 0..8 {
        let (running, most, sender) = (Arc::clone(&running), Arc::clone(&most), sender.clone());
        engine.spawn(move |_| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(20));
            running.fetch_sub(1, Ordering::SeqCst);
            let name = std::thread::current().name().map(str::to_owned);
            sender.send((index, name)).expect("receiver");
        });
    }
    assert!(engine.stats().renders_queued > 0, "jobs wait for a thread");
    let mut done: Vec<(usize, Option<String>)> = (0..8)
        .map(|_| {
            receiver
                .recv_timeout(Duration::from_secs(30))
                .expect("job ran")
        })
        .collect();
    assert_eq!(most.load(Ordering::SeqCst), 2);
    for (_, name) in &done {
        let name = name.as_deref().unwrap_or_default();
        assert!(name.starts_with("rentnerpdf-render-"), "thread {name}");
    }
    done.sort_unstable();
    assert_eq!(
        done.iter().map(|(index, _)| *index).collect::<Vec<_>>(),
        (0..8).collect::<Vec<_>>()
    );
    assert_eq!(engine.stats().renders_queued, 0);
}

#[test]
fn renders_on_render_threads_match_renders_on_the_caller() {
    let engine = Arc::new(engine(3));
    let json = Arc::new(long_document(400));
    let expected = engine.render(json.as_str()).expect("renders");
    // Every job waits until all are running, so they overlap for sure.
    let barrier = Arc::new(Barrier::new(3));
    let (sender, receiver) = mpsc::channel();
    for _ in 0..3 {
        let (json, barrier, sender) = (Arc::clone(&json), Arc::clone(&barrier), sender.clone());
        engine.spawn(move |engine| {
            barrier.wait();
            sender.send(engine.render(json.as_str())).expect("receiver");
        });
    }
    for _ in 0..3 {
        let pdf = receiver
            .recv_timeout(Duration::from_secs(60))
            .expect("render finished")
            .expect("renders");
        assert!(pdf == expected);
    }
}

#[test]
fn a_panicking_job_does_not_take_its_thread_down() {
    let engine = Arc::new(engine(1));
    engine.spawn(|_| std::panic::panic_any("a job panics"));
    let (sender, receiver) = mpsc::channel();
    engine.spawn(move |engine| {
        sender
            .send(engine.render(&long_document(3)))
            .expect("receiver");
    });
    let pdf = receiver
        .recv_timeout(Duration::from_secs(30))
        .expect("the next job runs");
    assert!(pdf.is_ok());
}

#[test]
fn a_dropped_engine_finishes_its_queued_jobs() {
    let engine = Arc::new(engine(1));
    let (sender, receiver) = mpsc::channel();
    for index in 0..3 {
        let sender = sender.clone();
        engine.spawn(move |engine| {
            sender
                .send((index, engine.render(&long_document(3)).is_ok()))
                .expect("receiver");
        });
    }
    // The jobs hold the engine; dropping the last outside handle is fine.
    drop(engine);
    for expected in 0..3 {
        let (index, ok) = receiver
            .recv_timeout(Duration::from_secs(30))
            .expect("job ran");
        assert_eq!((index, ok), (expected, true));
    }
}
