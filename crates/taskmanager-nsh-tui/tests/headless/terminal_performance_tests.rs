//! Terminal Performance digit-key bounds.

use super::*;

#[test]
fn resource_digits_are_bounded_and_one_based() {
    assert_eq!(resource_index("1"), Some(0));
    assert_eq!(resource_index("8"), Some(7));
    assert_eq!(resource_index("0"), None);
    assert_eq!(resource_index("9"), None);
    assert_eq!(resource_index("w"), None);
}
