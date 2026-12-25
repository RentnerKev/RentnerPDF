use super::{AssetCopies, AssetCopy, Buffers, MAX_SHARED_BYTES, MIN_BYTES};

#[test]
fn small_assets_share_a_buffer_up_to_its_limit() {
    let large = vec![1; MIN_BYTES];
    let small = vec![2; MIN_BYTES - 1];
    let fitting = MAX_SHARED_BYTES / small.len();
    let mut assets: Vec<&[u8]> = vec![&large, b"", b"logo"];
    assets.extend(std::iter::repeat_n(small.as_slice(), fitting + 1));

    let copies = AssetCopies::new(&assets, &Buffers::default());
    assert!(copies.shared.len() <= MAX_SHARED_BYTES);
    let own = |copy: &&AssetCopy| matches!(copy, AssetCopy::Own(_));
    assert_eq!(copies.assets.iter().filter(own).count(), 2);
    for (asset, copy) in assets.iter().zip(&copies.assets) {
        let bytes = match copy {
            AssetCopy::Shared(range) => &copies.shared[range.clone()],
            AssetCopy::Own(bytes) => bytes,
        };
        assert_eq!(bytes, *asset);
    }
}
