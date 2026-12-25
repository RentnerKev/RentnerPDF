use super::cache::BOX_MEASUREMENTS;
use super::cache::{CACHE_BLOCK_LEN, KEPT_MEASUREMENTS, Measurement, MeasurementCache};
use super::{LayoutCaches, LayoutInput, LayoutOutput, Size};

#[test]
fn boxes_keep_their_last_measurements() {
    let input = |width: usize| {
        LayoutInput::new(Size {
            width: Some(width as f32),
            height: None,
        })
    };
    for (may_grow, room, kept) in [
        (false, usize::MAX, KEPT_MEASUREMENTS),
        (true, usize::MAX, BOX_MEASUREMENTS),
        (true, KEPT_MEASUREMENTS, 2 * KEPT_MEASUREMENTS),
        (true, 0, KEPT_MEASUREMENTS),
    ] {
        let mut cache = MeasurementCache::new();
        let mut spare = room;
        for width in 0..100 {
            let entry = Measurement::new(input(width), &LayoutOutput::default());
            cache.store(entry, may_grow.then_some(&mut spare));
        }
        assert_eq!(cache.entries.len(), kept);
        assert_eq!(room - spare, kept - KEPT_MEASUREMENTS);
        assert!(cache.get(input(100 - kept)).is_some());
        assert!(cache.get(input(99 - kept)).is_none());
        cache.clear();
        assert!(cache.entries.capacity() <= KEPT_MEASUREMENTS);
    }
}

#[test]
fn layout_caches_cover_node_ids_across_blocks() {
    let end = 2 * CACHE_BLOCK_LEN + 1;
    let mut slots = vec![0; end];
    slots.insert(CACHE_BLOCK_LEN, LayoutCaches::SKIPPED);
    let mut caches = LayoutCaches::new(end + 1, Some(slots));
    assert_eq!(caches.entries.first.len(), CACHE_BLOCK_LEN);
    assert_eq!(caches.entries.rest.len(), 2);
    for index in 0..=end {
        let present = index != CACHE_BLOCK_LEN;
        assert_eq!(caches.get(index).is_some(), present);
        assert_eq!(caches.get_mut(index).is_some(), present);
    }
    assert!(caches.is_skipped(CACHE_BLOCK_LEN));
    assert!(caches.get(end + 1).is_none());
    assert!(caches.get_mut(end + 1).is_none());
    assert!(LayoutCaches::default().get(0).is_none());
}
