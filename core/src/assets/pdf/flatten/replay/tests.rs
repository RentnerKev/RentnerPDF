use super::ReplayCache;

#[test]
fn only_a_completed_recording_is_shared_by_the_admitted_page() -> Result<(), &'static str> {
    let cache = ReplayCache::new(1 << 16);
    assert!(cache.claim(0).is_none());
    cache.enable();
    assert!(cache.claim(1).is_none());
    let unfinished = cache.claim(0).ok_or("no recording permit")?;
    assert!(cache.claim(0).is_none());
    drop(unfinished);
    assert!(cache.get(0).is_none());
    let successful = cache
        .claim(0)
        .ok_or("abandoned recording prevented retry")?;
    let mut recording = successful.start();
    recording.pop_clip().ok_or("test exceeded the capacity")?;
    successful.finish(Some(recording));
    assert!(cache.get(0).is_some());
    assert!(cache.get(1).is_none());
    assert!(cache.claim(0).is_none());
    Ok(())
}
