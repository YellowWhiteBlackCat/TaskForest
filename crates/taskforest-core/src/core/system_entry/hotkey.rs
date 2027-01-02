//! Typed global show/hide hotkey chord validation, conflict detection, and
//! lifecycle planning (ADR-069).
//!
//! Registration is a typed plan only: no OS hotkey is registered here, no
//! low-level keyboard hook exists, and no key logger is represented. Chords
//! require a non-Shift modifier and reject reserved OS chords. Conflicts with
//! existing registrations return typed `HotkeyConflict`; unsupported platforms
//! and denied permission return typed errors.

use serde::{Deserialize, Serialize};

use crate::core::dangerous_actions::{DangerousActionAudit, PermissionState, PrivilegeRequirement};

use super::audit::{
    SystemEntryAuditEntry, SystemEntryAuditOutcome, SystemEntryAuditSpec, SystemEntryAuditTarget,
};
use super::error::SystemEntryError;
use super::model::{
    SystemEntryAction, SystemEntryActionKind, SystemEntryCapability, SystemEntryExecutionState,
    SystemEntryIdentityField, SystemEntryIdentityIssue, SystemEntryPlatform,
    SystemEntryPreferences,
};
use super::steps::{SystemEntryStep, indexed_steps};
use super::validation::{
    validate_audit, validate_capability_opt_in, validate_confirmation, validate_permission_gate,
    validate_platform_support,
};

/// Maximum bounded owner text retained for one hotkey registration.
pub const MAX_HOTKEY_OWNER_CHARS: usize = 128;
/// Maximum existing registrations retained in one fixture/request.
pub const MAX_HOTKEY_REGISTRATIONS: usize = 128;

/// Typed key of a global hotkey chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyKey {
    Letter(char),
    Digit(u8),
    Function(u8),
    Escape,
    Tab,
    Space,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
}

impl HotkeyKey {
    fn validate(self) -> Result<(), HotkeyChordError> {
        match self {
            Self::Letter(ch) if ch.is_ascii_uppercase() => Ok(()),
            Self::Digit(digit) if digit <= 9 => Ok(()),
            Self::Function(number) if (1..=24).contains(&number) => Ok(()),
            Self::Letter(_) | Self::Digit(_) | Self::Function(_) => {
                Err(HotkeyChordError::InvalidKey)
            }
            Self::Escape
            | Self::Tab
            | Self::Space
            | Self::Insert
            | Self::Delete
            | Self::Home
            | Self::End
            | Self::PageUp
            | Self::PageDown => Ok(()),
        }
    }

    /// Stable machine token used by confirmation bindings and audit.
    #[must_use]
    pub fn stable_token(self) -> String {
        match self {
            Self::Letter(ch) => format!("letter:{ch}"),
            Self::Digit(digit) => format!("digit:{digit}"),
            Self::Function(number) => format!("f{number}"),
            Self::Escape => "escape".to_owned(),
            Self::Tab => "tab".to_owned(),
            Self::Space => "space".to_owned(),
            Self::Insert => "insert".to_owned(),
            Self::Delete => "delete".to_owned(),
            Self::Home => "home".to_owned(),
            Self::End => "end".to_owned(),
            Self::PageUp => "page_up".to_owned(),
            Self::PageDown => "page_down".to_owned(),
        }
    }

    fn parse_token(token: &str) -> Option<Self> {
        let upper = token.to_ascii_uppercase();
        if upper.len() == 1 {
            let ch = upper.chars().next()?;
            if ch.is_ascii_uppercase() {
                return Some(Self::Letter(ch));
            }
            if let Some(digit) = ch.to_digit(10) {
                return u8::try_from(digit).ok().map(Self::Digit);
            }
        }
        if let Some(rest) = upper.strip_prefix('F')
            && !rest.is_empty()
            && rest.chars().all(|ch| ch.is_ascii_digit())
        {
            let number = rest.parse::<u8>().ok()?;
            return (1..=24).contains(&number).then_some(Self::Function(number));
        }
        match upper.as_str() {
            "ESC" | "ESCAPE" => Some(Self::Escape),
            "TAB" => Some(Self::Tab),
            "SPACE" => Some(Self::Space),
            "INS" | "INSERT" => Some(Self::Insert),
            "DEL" | "DELETE" => Some(Self::Delete),
            "HOME" => Some(Self::Home),
            "END" => Some(Self::End),
            "PGUP" | "PAGEUP" | "PAGE_UP" => Some(Self::PageUp),
            "PGDN" | "PAGEDOWN" | "PAGE_DOWN" => Some(Self::PageDown),
            _ => None,
        }
    }
}

/// Typed reason a chord was rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "hotkey_issue", rename_all = "snake_case")]
pub enum HotkeyChordError {
    Empty,
    MissingKey,
    UnknownToken { token: String },
    DuplicateModifier { token: String },
    MultipleKeys,
    ModifierRequired,
    ReservedChord,
    InvalidKey,
}

/// Validated global show/hide hotkey chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HotkeyChord {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub win: bool,
    pub key: HotkeyKey,
}

impl HotkeyChord {
    /// Construct a chord.
    #[must_use]
    pub const fn new(ctrl: bool, alt: bool, shift: bool, win: bool, key: HotkeyKey) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            win,
            key,
        }
    }

    /// Parse a canonical `Ctrl+Shift+Space`-style chord text.
    pub fn parse(input: &str) -> Result<Self, HotkeyChordError> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err(HotkeyChordError::Empty);
        }
        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut win = false;
        let mut key: Option<HotkeyKey> = None;
        for raw in trimmed.split('+') {
            let token = raw.trim();
            if token.is_empty() {
                return Err(HotkeyChordError::Empty);
            }
            let lower = token.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => {
                    if ctrl {
                        return Err(HotkeyChordError::DuplicateModifier {
                            token: token.to_owned(),
                        });
                    }
                    ctrl = true;
                }
                "alt" => {
                    if alt {
                        return Err(HotkeyChordError::DuplicateModifier {
                            token: token.to_owned(),
                        });
                    }
                    alt = true;
                }
                "shift" => {
                    if shift {
                        return Err(HotkeyChordError::DuplicateModifier {
                            token: token.to_owned(),
                        });
                    }
                    shift = true;
                }
                "win" | "windows" | "meta" | "super" => {
                    if win {
                        return Err(HotkeyChordError::DuplicateModifier {
                            token: token.to_owned(),
                        });
                    }
                    win = true;
                }
                _ => {
                    if key.is_some() {
                        return Err(HotkeyChordError::MultipleKeys);
                    }
                    let Some(parsed) = HotkeyKey::parse_token(token) else {
                        return Err(HotkeyChordError::UnknownToken {
                            token: token.to_owned(),
                        });
                    };
                    key = Some(parsed);
                }
            }
        }
        let Some(key) = key else {
            return Err(HotkeyChordError::MissingKey);
        };
        let chord = Self {
            ctrl,
            alt,
            shift,
            win,
            key,
        };
        chord.validate()?;
        Ok(chord)
    }

    /// Validate modifiers, key range, and reserved OS chords.
    pub fn validate(&self) -> Result<(), HotkeyChordError> {
        self.key.validate()?;
        if !self.ctrl && !self.alt && !self.win {
            return Err(HotkeyChordError::ModifierRequired);
        }
        let reserved = (self.ctrl
            && self.shift
            && !self.alt
            && !self.win
            && self.key == HotkeyKey::Escape)
            || (self.ctrl && self.alt && !self.shift && !self.win && self.key == HotkeyKey::Delete);
        if reserved {
            return Err(HotkeyChordError::ReservedChord);
        }
        Ok(())
    }

    /// Stable machine token used by confirmation bindings and audit.
    #[must_use]
    pub fn stable_token(&self) -> String {
        let mut token = String::new();
        if self.ctrl {
            token.push_str("ctrl+");
        }
        if self.alt {
            token.push_str("alt+");
        }
        if self.shift {
            token.push_str("shift+");
        }
        if self.win {
            token.push_str("win+");
        }
        token.push_str(&self.key.stable_token());
        token
    }
}

/// Lifecycle action for a hotkey plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotkeyLifecycleAction {
    Register,
    Unregister,
}

impl HotkeyLifecycleAction {
    /// Stable machine token.
    #[must_use]
    pub const fn stable_token(self) -> &'static str {
        match self {
            Self::Register => "register",
            Self::Unregister => "unregister",
        }
    }

    const fn action_kind(self) -> SystemEntryActionKind {
        match self {
            Self::Register => SystemEntryActionKind::RegisterShowHideHotkey,
            Self::Unregister => SystemEntryActionKind::UnregisterShowHideHotkey,
        }
    }
}

/// One existing hotkey registration reported by the adapter/fixture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyRegistration {
    pub chord: HotkeyChord,
    pub owner: String,
}

/// Caller request for one typed hotkey register/unregister plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyRegistrationRequest {
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub preferences: SystemEntryPreferences,
    #[serde(default)]
    pub consent: Option<super::model::SystemEntryConsent>,
    #[serde(default)]
    pub permission: PermissionState,
    pub lifecycle: HotkeyLifecycleAction,
    pub chord: HotkeyChord,
    pub owner: String,
    #[serde(default)]
    pub existing_registrations: Vec<HotkeyRegistration>,
    #[serde(default)]
    pub confirmation: Option<super::confirmation::SystemEntryConfirmation>,
    pub audit: DangerousActionAudit,
}

/// Validated hotkey registration plan. Never executes and never registers a
/// low-level keyboard hook.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyRegistrationPlan {
    pub action: SystemEntryAction,
    pub kind: SystemEntryActionKind,
    pub platform: SystemEntryPlatform,
    pub snapshot_revision: u64,
    pub lifecycle: HotkeyLifecycleAction,
    pub chord: HotkeyChord,
    pub owner: String,
    pub existing_registration_count: usize,
    pub privilege_requirement: PrivilegeRequirement,
    pub permission_gate: super::error::SystemEntryPermissionGate,
    pub confirmation: super::confirmation::SystemEntryConfirmation,
    pub audit: DangerousActionAudit,
    pub steps: Vec<SystemEntryStep>,
    pub release_on_disable: bool,
    pub uses_low_level_keyboard_hook: bool,
    pub rollback_available: bool,
    pub execution: SystemEntryExecutionState,
}

impl HotkeyRegistrationPlan {
    /// Build the planned audit entry at request time.
    #[must_use]
    pub fn planned_audit_entry(&self) -> SystemEntryAuditEntry {
        self.audit_entry(self.audit.requested_at_ms, SystemEntryAuditOutcome::Planned)
    }

    /// Build an audit entry for this exact plan and outcome.
    #[must_use]
    pub fn audit_entry(
        &self,
        at_ms: u64,
        outcome: SystemEntryAuditOutcome,
    ) -> SystemEntryAuditEntry {
        SystemEntryAuditEntry::planned(
            &self.audit,
            SystemEntryAuditSpec {
                platform: self.platform,
                action_kind: self.kind,
                target: SystemEntryAuditTarget::Hotkey { chord: self.chord },
                snapshot_revision: self.snapshot_revision,
                backup_reference: None,
                privilege_requirement: self.privilege_requirement,
                rollback_available: self.rollback_available,
            },
        )
        .with_outcome(at_ms, outcome)
    }
}

fn validate_owner(owner: &str) -> Result<(), SystemEntryError> {
    let issue = if owner.is_empty() {
        SystemEntryIdentityIssue::Empty
    } else if owner.trim() != owner {
        SystemEntryIdentityIssue::WhitespacePadding
    } else if owner.chars().any(char::is_control) {
        SystemEntryIdentityIssue::ControlCharacter
    } else if owner.contains('*') || owner.contains('?') {
        SystemEntryIdentityIssue::Wildcard
    } else if owner.chars().count() > MAX_HOTKEY_OWNER_CHARS {
        SystemEntryIdentityIssue::TooLong
    } else {
        return Ok(());
    };
    Err(SystemEntryError::InvalidIdentity {
        field: SystemEntryIdentityField::HotkeyOwner,
        issue,
    })
}

/// Validate and plan one hotkey register/unregister action without executing
/// anything.
///
/// Registration requires the capability to be opted in with explicit consent;
/// unregistration is allowed even after opt-out so disable/exit can always
/// release the chord. Conflicts and denied/unsupported platforms fail closed.
pub fn plan_hotkey_registration(
    request: &HotkeyRegistrationRequest,
) -> Result<HotkeyRegistrationPlan, SystemEntryError> {
    let kind = request.lifecycle.action_kind();
    validate_platform_support(request.platform, kind)?;
    if request.lifecycle == HotkeyLifecycleAction::Register {
        validate_capability_opt_in(
            &request.preferences,
            request.consent.as_ref(),
            SystemEntryCapability::GlobalShowHideHotkey,
        )?;
    }
    request
        .chord
        .validate()
        .map_err(|issue| SystemEntryError::InvalidHotkey { issue })?;
    validate_owner(&request.owner)?;
    if request.existing_registrations.len() > MAX_HOTKEY_REGISTRATIONS {
        return Err(SystemEntryError::InvalidIdentity {
            field: SystemEntryIdentityField::HotkeyOwner,
            issue: SystemEntryIdentityIssue::TooLong,
        });
    }
    for registration in &request.existing_registrations {
        registration
            .chord
            .validate()
            .map_err(|issue| SystemEntryError::InvalidHotkey { issue })?;
        validate_owner(&registration.owner)?;
    }
    let privilege_requirement = PrivilegeRequirement::Unprivileged;
    let permission_gate = validate_permission_gate(
        request.platform,
        kind,
        privilege_requirement,
        request.permission,
    )?;

    match request.lifecycle {
        HotkeyLifecycleAction::Register => {
            if let Some(existing) = request
                .existing_registrations
                .iter()
                .find(|registration| registration.chord == request.chord)
            {
                return Err(SystemEntryError::HotkeyConflict {
                    chord: request.chord,
                    owner: existing.owner.clone(),
                });
            }
        }
        HotkeyLifecycleAction::Unregister => {
            if let Some(other) = request.existing_registrations.iter().find(|registration| {
                registration.chord == request.chord && registration.owner != request.owner
            }) {
                return Err(SystemEntryError::HotkeyConflict {
                    chord: request.chord,
                    owner: other.owner.clone(),
                });
            }
            let owned = request.existing_registrations.iter().any(|registration| {
                registration.chord == request.chord && registration.owner == request.owner
            });
            if !owned {
                return Err(SystemEntryError::HotkeyNotRegistered {
                    chord: request.chord,
                });
            }
        }
    }

    validate_audit(&request.audit)?;
    let action = match request.lifecycle {
        HotkeyLifecycleAction::Register => SystemEntryAction::RegisterShowHideHotkey {
            chord: request.chord,
        },
        HotkeyLifecycleAction::Unregister => SystemEntryAction::UnregisterShowHideHotkey {
            chord: request.chord,
        },
    };
    let confirmation = validate_confirmation(
        &action,
        request.snapshot_revision,
        request.confirmation.as_ref(),
    )?;
    let operations = match request.lifecycle {
        HotkeyLifecycleAction::Register => vec![
            super::steps::SystemEntryOperation::VerifyHotkeyAvailable {
                chord: request.chord,
            },
            super::steps::SystemEntryOperation::RegisterHotkey {
                chord: request.chord,
            },
        ],
        HotkeyLifecycleAction::Unregister => vec![
            super::steps::SystemEntryOperation::UnregisterHotkey {
                chord: request.chord,
            },
            super::steps::SystemEntryOperation::VerifyHotkeyReleased {
                chord: request.chord,
            },
        ],
    };
    Ok(HotkeyRegistrationPlan {
        action,
        kind,
        platform: request.platform,
        snapshot_revision: request.snapshot_revision,
        lifecycle: request.lifecycle,
        chord: request.chord,
        owner: request.owner.clone(),
        existing_registration_count: request.existing_registrations.len(),
        privilege_requirement,
        permission_gate,
        confirmation,
        audit: request.audit.clone(),
        steps: indexed_steps(operations),
        release_on_disable: true,
        uses_low_level_keyboard_hook: false,
        rollback_available: true,
        execution: SystemEntryExecutionState::PlannedNotExecuted,
    })
}
