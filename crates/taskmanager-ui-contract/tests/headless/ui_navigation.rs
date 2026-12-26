use super::*;
use taskmanager_application::{AppAction, KeyCode, Modifiers};

#[test]
fn descriptors_follow_the_application_page_order_without_a_second_page_list() {
    let descriptors = page_descriptors();
    let pages = descriptors.map(|item| item.page);

    assert_eq!(pages, AppPage::ALL);
    for item in descriptors {
        assert_eq!(item.command.action(), select_page_action(item.page));
        assert!(matches!(item.label, MessageKey::CommandLabel(_)));
        assert!(matches!(
            item.description,
            MessageKey::CommandDescription(_)
        ));
        assert!(page_key_chord(item.page).is_some());
    }
}

#[test]
fn page_commands_have_distinct_icons_and_default_shortcuts() {
    let descriptors = page_descriptors();

    for (index, item) in descriptors.iter().enumerate() {
        assert!(
            descriptors[index + 1..]
                .iter()
                .all(|other| other.command != item.command)
        );
        assert!(
            descriptors[index + 1..]
                .iter()
                .all(|other| other.icon != item.icon)
        );
        assert!(page_shortcut(item.page).is_some());
    }
}

#[test]
fn surface_entries_have_distinct_owner_presentation_and_shortcuts() {
    let entries = surface_entry_descriptors();
    assert_eq!(entries.map(|item| item.entry), SurfaceEntry::ALL);
    for entry in entries {
        assert!(matches!(entry.label, MessageKey::CommandLabel(_)));
        assert!(matches!(
            entry.description,
            MessageKey::CommandDescription(_)
        ));
        assert_eq!(
            entry.command.action(),
            entry_label_action(entry.entry),
            "the entry's command opens exactly its own surface"
        );
        assert_eq!(
            surface_entry_shortcut(entry.entry).map(|binding| binding.chord),
            surface_entry_key_chord(entry.entry)
        );
        assert!(surface_entry_key_chord(entry.entry).is_some());
    }
    assert_ne!(entries[0].command, entries[1].command);
    assert_ne!(entries[0].icon, entries[1].icon);
    assert_eq!(
        surface_entry_key_chord(SurfaceEntry::Containers),
        Some(KeyChord::new(KeyCode::Digit9, Modifiers::ALT))
    );
    assert_eq!(
        surface_entry_key_chord(SurfaceEntry::Health),
        Some(KeyChord::new(KeyCode::Digit0, Modifiers::ALT))
    );
}

const fn select_page_action(page: AppPage) -> AppAction {
    AppAction::SelectPage(page)
}

const fn entry_label_action(entry: SurfaceEntry) -> AppAction {
    match entry {
        SurfaceEntry::Containers => AppAction::OpenContainers,
        SurfaceEntry::Health => AppAction::OpenHealth,
    }
}
