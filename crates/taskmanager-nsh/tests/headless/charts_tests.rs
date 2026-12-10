use super::hover_index;

#[test]
fn hover_index_maps_position_to_nearest_sample() {
    assert_eq!(hover_index(0.0, 100.0, 11), Some(0));
    assert_eq!(hover_index(50.0, 100.0, 11), Some(5));
    assert_eq!(hover_index(100.0, 100.0, 11), Some(10));
    assert_eq!(hover_index(54.0, 100.0, 11), Some(5));
    assert_eq!(hover_index(56.0, 100.0, 11), Some(6));
}

#[test]
fn hover_index_clamps_and_rejects_degenerate_inputs() {
    assert_eq!(hover_index(-20.0, 100.0, 11), Some(0));
    assert_eq!(hover_index(400.0, 100.0, 11), Some(10));
    assert_eq!(hover_index(50.0, 100.0, 1), None);
    assert_eq!(hover_index(50.0, 0.0, 11), None);
    assert_eq!(hover_index(f32::NAN, 100.0, 11), None);
}
