//! Performance-page keyboard vocabulary owned by the terminal host.

use taskmanager_nsh_surface::bridge::{PageKind, ViewModel};

use super::Controls;

/// Bare digits select the corresponding visible Performance sidebar row.
/// The shared projection owns row order and identity; this helper only keeps
/// the legacy eight-key range bounded before the host checks the row exists.
pub(super) fn resource_index(key: &str) -> Option<usize> {
    let index = key.parse::<usize>().ok()?.checked_sub(1)?;
    (index < 8).then_some(index)
}

pub(super) fn select_digit(controls: &Controls, model: &ViewModel, key: &str) -> bool {
    if model.page != PageKind::Performance {
        return false;
    }
    let Some(index) = resource_index(key) else {
        return false;
    };
    let Some(device) = model.sidebar_devices.get(index) else {
        return false;
    };
    let device_key = device.key.clone();
    controls.offset.set(0);
    controls.apply(move |session| session.select_device(&device_key));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resource_digits_are_bounded_and_one_based() {
        assert_eq!(resource_index("1"), Some(0));
        assert_eq!(resource_index("8"), Some(7));
        assert_eq!(resource_index("0"), None);
        assert_eq!(resource_index("9"), None);
        assert_eq!(resource_index("w"), None);
    }
}
