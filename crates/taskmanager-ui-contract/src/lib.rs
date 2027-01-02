//! Toolkit-neutral semantic contracts shared by graphical and text frontends.

#![forbid(unsafe_code)]

mod accessibility;
mod capabilities;
pub mod columns;
mod command;
pub mod diagnostic_workbench;
mod feature_coverage;
mod focus;
mod functional;
mod icon;
mod keybindings;
mod message;
pub mod navigation;
pub mod ops_settings;
mod overlay;
pub mod parity_workbench;
pub mod presentation;
mod text_edit;

pub use accessibility::AlertRuleInput;
pub use accessibility::{
    AccessibilityActionRejection, AccessibilityActionRequest, AccessibilityBridge,
    AccessibilityBridgeCapability, AccessibilityBridgeError, AccessibilityBridgeFeatures,
    AccessibilityBridgeStatus, AccessibilityPublication, AccessibilityUnavailableReason,
    DetachedAccessibilityBridge, GraphSummary, ModalInput, ProcessAggregateSemantics,
    ProcessGroupRowInput, ProcessRowBehavior, ProcessRowInput, ProcessRowObservations,
    SemanticAction, SemanticLiveRegion, SemanticNode, SemanticNodeId, SemanticNodeIssue,
    SemanticNumericValue, SemanticRole, SemanticSnapshot, SemanticSnapshotBuilder,
    SemanticSnapshotError, SemanticSort, SemanticState,
};
pub use capabilities::{
    CapabilityCoverageStatus, CapabilityEntry, CapabilityFinding, CapabilityFindingKind,
    CapabilitySemanticSpec, CapabilitySupport, ComponentCapability, FrontendCapabilityDeclaration,
    capability_drift, capability_findings, capability_report,
};
pub use columns::{
    COLUMN_WIDTH_KEYBOARD_STEP, COLUMN_WIDTH_MAX, COLUMN_WIDTH_MIN, ColumnResizePolicy,
    EXTENDED_PROCESS_COLUMNS, PROCESS_COLUMN_GAP, PROCESS_COLUMNS, PROCESS_CPU_TOKEN,
    PROCESS_NAME_TOKEN, PROCESS_SELECTION_WIDTH, PROCESS_TREND_WIDTH, ProcessColumnSpec,
    ProcessTableLayout, find, find_any,
};
pub use command::{CommandDescriptor, descriptor};
pub use diagnostic_workbench::{
    DIAGNOSTIC_WORKBENCH, DiagnosticCapabilitySpec, diagnostic_capability_for_scene,
    diagnostic_capability_spec, diagnostic_feature,
};
pub use feature_coverage::{
    BLUEPRINT_ITEM_COUNT, BlueprintDisposition, BlueprintDispositionFinding,
    BlueprintDispositionRow, BlueprintDispositionTable, FEATURE_INDEPENDENT_CAPABILITIES,
    FeatureArea, FeatureCoverageDeclaration, FeatureCoverageEntry, FeatureCoverageFinding,
    FeatureCoverageFindingKind, FeatureCoverageStatus, FeatureId, FeatureOrigin,
    FeaturePlatformCell, FeaturePlatformLedger, FeaturePlatformStatus, FeatureSemanticSpec,
    MISSING_DECLARATION_REASON, MISSING_UNSUPPORTED_REASON, NO_EVIDENCE, PLATFORM_GATE_BASELINE,
    PLATFORM_GATE_POLICY, PartialCause, PlatformBinding, PlatformGateBaseline, PlatformGateFinding,
    PlatformGatePolicy, PlatformGateRule, PlatformUnavailability, blueprint_disposition_findings,
    classify, feature_coverage_drift, feature_coverage_findings, feature_coverage_report,
    feature_platform_cell_findings, feature_platform_gate_findings, feature_platform_report,
};
pub use focus::{
    FocusCycle, FocusCycleStep, FocusRestoreToken, FocusTarget, InputModality, ModalFocusPolicy,
};
pub use functional::{
    ContractLayer, FrontendFunctionalDeclaration, FunctionalEntry, FunctionalFinding,
    FunctionalFindingKind, FunctionalStatus, IntentFamily, IntentLifecycle, ProductIntent,
    ProductIntentSpec, SurfaceDecision, TargetContract, functional_drift, functional_findings,
    functional_report,
};
pub use icon::{FactTone, IconId};
pub use keybindings::{
    Binding, BindingCoverageStatus, BindingEntry, FrontendBindingDeclaration, FrontendShape,
    coverage_report, drift_findings, empty_binding_tokens,
};
pub use message::MessageKey;
pub use navigation::{
    PageDescriptor, SurfaceEntry, SurfaceEntryDescriptor, command_key_chord, command_shortcut,
    page_descriptor, page_descriptors, page_key_chord, page_shortcut, surface_entry_descriptor,
    surface_entry_descriptors, surface_entry_key_chord, surface_entry_shortcut,
};
pub use overlay::{
    OverlayDismissCause, OverlayDismissContext, OverlayDismissOutcome, OverlayEvent, OverlayKind,
    OverlayKindOf, OverlaySlot, OverlaySlotCommand, OverlaySlotOutcome, OverlayTransition,
    dismiss_outcome, tooltip_dismisses,
};
pub use parity_workbench::{
    PARITY_WORKBENCH, ParityCapabilitySpec, parity_capability_for_scene, parity_capability_spec,
    parity_column_is_registered, parity_primary_feature,
};
pub use text_edit::{
    TextEditState, TextMotion, char_boundary_at_or_before, line_range, word_range,
};
