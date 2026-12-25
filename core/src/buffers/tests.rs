use super::{Buffers, MAX_IDLE_RENDERS, MAX_KEPT_BYTES, MIN_BYTES};

fn capacities(buffers: &Buffers) -> Vec<usize> {
    let state = buffers.lock();
    state
        .kept
        .iter()
        .map(|kept| kept.bytes.capacity())
        .collect()
}

#[test]
fn a_kept_buffer_is_reused_empty_and_only_for_similar_sizes() {
    let buffers = Buffers::default();
    buffers.give(vec![1; 4 * MIN_BYTES]);
    buffers.give(vec![1; 3 * MIN_BYTES]);

    // Too small a request leaves both, too large a one as well.
    assert!(buffers.take(MIN_BYTES).capacity() < 2 * MIN_BYTES);
    assert!(buffers.take(5 * MIN_BYTES).capacity() >= 5 * MIN_BYTES);
    assert_eq!(capacities(&buffers), [4 * MIN_BYTES, 3 * MIN_BYTES]);

    let best = buffers.take(2 * MIN_BYTES);
    assert_eq!((best.len(), best.capacity()), (0, 3 * MIN_BYTES));
    assert_eq!(capacities(&buffers), [4 * MIN_BYTES]);
}

#[test]
fn the_buffers_used_last_stay_below_the_limit() {
    let buffers = Buffers::default();
    buffers.give(Vec::with_capacity(MIN_BYTES - 1));
    buffers.give(Vec::with_capacity(MAX_KEPT_BYTES + 1));
    assert!(capacities(&buffers).is_empty());

    let part = MAX_KEPT_BYTES / 4;
    for extra in 0..6 {
        buffers.give(Vec::with_capacity(part - extra));
    }
    assert_eq!(
        capacities(&buffers),
        [part - 2, part - 3, part - 4, part - 5]
    );
    buffers.give(Vec::with_capacity(MAX_KEPT_BYTES));
    assert_eq!(capacities(&buffers), [MAX_KEPT_BYTES]);
}

#[test]
fn small_renders_free_the_buffers_of_a_large_one() {
    // The limit counts from the last use, whenever that was.
    for earlier in [1, 63, 64, 65] {
        let buffers = Buffers::default();
        for _ in 0..earlier {
            buffers.begin_render();
        }
        buffers.give(Vec::with_capacity(MIN_BYTES));
        for _ in 1..MAX_IDLE_RENDERS {
            buffers.begin_render();
        }
        assert_eq!(capacities(&buffers), [MIN_BYTES]);
        buffers.begin_render();
        assert!(capacities(&buffers).is_empty());
    }
}

#[test]
fn a_closed_store_frees_its_buffers_and_keeps_no_late_ones() {
    let buffers = Buffers::default();
    buffers.give(Vec::with_capacity(2 * MIN_BYTES));
    let late = buffers.take(MIN_BYTES);
    buffers.give(Vec::with_capacity(3 * MIN_BYTES));

    buffers.close();
    assert!(capacities(&buffers).is_empty());
    buffers.give(late);
    assert!(capacities(&buffers).is_empty());
    assert!(buffers.take(MIN_BYTES).capacity() >= MIN_BYTES);
}
