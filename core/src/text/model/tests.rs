use super::{Cluster, ClusterFlags};

#[test]
fn wide_cluster_indices_round_trip_without_truncation() {
    let boundary = u32::MAX as usize;
    let flags = ClusterFlags::BREAK_BEFORE.with(ClusterFlags::HYPHEN, true);
    let cluster = Cluster::new(boundary - 3..boundary, 0..1, 0, 7.0, flags);
    let wide = cluster.relocate(boundary..boundary + 4, boundary..boundary + 2, boundary + 1);
    assert_eq!(wide.text(), boundary..boundary + 4);
    assert_eq!(wide.glyphs(), boundary..boundary + 2);
    assert_eq!(wide.run(), boundary + 1);
    assert_eq!(wide.advance().to_bits(), 7.0_f32.to_bits());
    assert!(wide.break_before() && wide.is_hyphenation_point());
}
