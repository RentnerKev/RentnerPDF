use std::num::NonZeroUsize;

use super::{Active, Engine, EngineOptions, Error, Parallel, Threads};
use crate::parallel::SHAPING_ITEMS_PER_WORKER;

#[test]
fn each_dispatch_uses_the_pool_only_when_the_render_is_alone() -> Result<(), Error> {
    let engine = Engine::new(EngineOptions {
        threads: Threads::Count(NonZeroUsize::MIN.saturating_add(1)),
        ..EngineOptions::default()
    })?;
    let parallel = Parallel::for_engine(&engine);
    let _first = Active::new(&engine.active);
    let caller = std::thread::current().id();
    let jobs = std::sync::Arc::new(vec![(); 2]);
    let expensive = || parallel.map_expensive(&jobs, |()| std::thread::current().id());
    let map_items = |items: usize| {
        parallel.map(
            items,
            || vec![std::thread::current().id(); items],
            || |claims| claims.each(|_| std::thread::current().id()),
        )
    };
    let items = 2 * SHAPING_ITEMS_PER_WORKER;
    let map = || map_items(items);

    {
        let _second = Active::new(&engine.active);
        assert!(!parallel.is_enabled());
        assert!(expensive().iter().all(|&thread| thread == caller));
        assert!(map().iter().all(|&thread| thread == caller));
    }

    assert!(parallel.is_enabled());
    assert_eq!(expensive().len(), 2);
    assert_eq!(map().len(), items);
    let below_cutoff = map_items(items - 1);
    assert!(below_cutoff.iter().all(|&thread| thread == caller));

    {
        let _second = Active::new(&engine.active);
        assert!(!parallel.is_enabled());
        assert!(expensive().iter().all(|&thread| thread == caller));
        assert!(map().iter().all(|&thread| thread == caller));
    }

    assert!(parallel.is_enabled());
    assert_eq!(expensive().len(), 2);
    Ok(())
}
