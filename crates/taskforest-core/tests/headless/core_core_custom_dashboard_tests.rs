//! Behavior tests for typed custom dashboards and preset pages (OPS-0913).

use super::*;
use crate::core::diagnostic_workbench::DiagnosticEvidenceState;

fn minimal_card() -> DashboardCard {
    DashboardCard {
        id: "cpu".to_owned(),
        title_key: "dashboard.card.cpu_usage".to_owned(),
        kind: DashboardCardKind::Gauge,
        metric: DashboardMetricRef::new(DashboardMetric::CpuUsagePercent)
            .with_range(DashboardRange::fixed(0.0, 100.0)),
        placement: DashboardPlacement::new(0, 0, 2, 3),
    }
}

fn minimal_page() -> DashboardPage {
    DashboardPage {
        id: "page.main".to_owned(),
        title_key: "dashboard.page.main.title".to_owned(),
        grid: DashboardGrid::new(4, 6),
        sections: vec![DashboardSection {
            id: "section.cpu".to_owned(),
            title_key: "dashboard.section.cpu.title".to_owned(),
            placement: DashboardPlacement::new(0, 0, 4, 6),
            cards: vec![minimal_card()],
        }],
    }
}

fn minimal_document() -> DashboardDocument {
    DashboardDocument::new(vec![minimal_page()])
}

fn card_named(id: &str, placement: DashboardPlacement) -> DashboardCard {
    DashboardCard {
        id: id.to_owned(),
        title_key: "dashboard.card.cpu_usage".to_owned(),
        kind: DashboardCardKind::Line,
        metric: DashboardMetricRef::new(DashboardMetric::CpuUsagePercent),
        placement,
    }
}

fn mutated_json(
    document: &DashboardDocument,
    mutate: impl FnOnce(&mut serde_json::Value),
) -> String {
    let json = export_dashboard_json(document).expect("valid document exports");
    let mut value: serde_json::Value = serde_json::from_str(&json).expect("valid JSON value");
    mutate(&mut value);
    serde_json::to_string(&value).expect("mutated value serializes")
}

fn legacy_v1_json() -> String {
    r#"{
        "schema": "taskforest.custom-dashboard",
        "version": 1,
        "pages": [
            {
                "id": "legacy.page",
                "title_key": "dashboard.legacy.page.title",
                "columns": 12,
                "sections": [
                    {
                        "id": "legacy.section",
                        "title_key": "dashboard.legacy.section.title",
                        "row": 0,
                        "column": 0,
                        "row_span": 6,
                        "column_span": 12,
                        "cards": [
                            {
                                "id": "legacy.cpu",
                                "title_key": "dashboard.card.cpu_usage",
                                "kind": "sparkline",
                                "metric_id": "cpu_usage_percent",
                                "row": 0,
                                "column": 0,
                                "row_span": 3,
                                "column_span": 6
                            }
                        ]
                    }
                ]
            }
        ]
    }"#
    .to_owned()
}

#[test]
fn schema_v2_export_is_deterministic_and_round_trips() {
    let document = minimal_document();
    document.validate().expect("minimal document is valid");
    let first = export_dashboard_json(&document).expect("export");
    let second = export_dashboard_json(&document).expect("export again");
    assert_eq!(first, second);
    assert_eq!(
        first,
        concat!(
            "{\n",
            "  \"schema\": \"taskforest.custom-dashboard\",\n",
            "  \"schema_version\": 2,\n",
            "  \"pages\": [\n",
            "    {\n",
            "      \"id\": \"page.main\",\n",
            "      \"title_key\": \"dashboard.page.main.title\",\n",
            "      \"grid\": {\n",
            "        \"rows\": 4,\n",
            "        \"columns\": 6\n",
            "      },\n",
            "      \"sections\": [\n",
            "        {\n",
            "          \"id\": \"section.cpu\",\n",
            "          \"title_key\": \"dashboard.section.cpu.title\",\n",
            "          \"placement\": {\n",
            "            \"row\": 0,\n",
            "            \"column\": 0,\n",
            "            \"row_span\": 4,\n",
            "            \"column_span\": 6\n",
            "          },\n",
            "          \"cards\": [\n",
            "            {\n",
            "              \"id\": \"cpu\",\n",
            "              \"title_key\": \"dashboard.card.cpu_usage\",\n",
            "              \"kind\": \"gauge\",\n",
            "              \"metric\": {\n",
            "                \"metric\": \"cpu_usage_percent\",\n",
            "                \"unit\": \"percent\",\n",
            "                \"aggregation\": \"instant\",\n",
            "                \"range\": {\n",
            "                  \"min\": 0.0,\n",
            "                  \"max\": 100.0\n",
            "                },\n",
            "                \"scale\": \"linear\",\n",
            "                \"format\": {\n",
            "                  \"precision\": 1,\n",
            "                  \"compact\": false\n",
            "                }\n",
            "              },\n",
            "              \"placement\": {\n",
            "                \"row\": 0,\n",
            "                \"column\": 0,\n",
            "                \"row_span\": 2,\n",
            "                \"column_span\": 3\n",
            "              }\n",
            "            }\n",
            "          ]\n",
            "        }\n",
            "      ]\n",
            "    }\n",
            "  ]\n",
            "}\n",
        )
    );
    assert!(!first.contains("preset"));
    assert!(!first.contains("script"));
    assert!(!first.contains("url"));

    let parsed = parse_dashboard_document(&first).expect("import");
    assert_eq!(parsed.migrated_from, None);
    assert_eq!(parsed.document, document);
    assert_eq!(import_dashboard_json(&first).expect("import doc"), document);

    let preset_document = DashboardDocument::with_preset(
        DashboardPresetMetadata::new("community.example", "dashboard.preset.example.title")
            .with_author_label("Local Team"),
        vec![minimal_page()],
    );
    let json = export_dashboard_json(&preset_document).expect("preset export");
    assert!(json.contains("\"author_label\": \"Local Team\""));
    assert_eq!(
        import_dashboard_json(&json).expect("preset import"),
        preset_document
    );
}

#[test]
fn invalid_json_fields_kinds_and_sizes_are_rejected() {
    let document = minimal_document();

    let unknown_kind = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["kind"] = "pie".into();
    });
    assert!(matches!(
        import_dashboard_json(&unknown_kind),
        Err(DashboardTransferError::InvalidJson(_))
    ));

    let unknown_metric = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["metric"] = "invented_metric".into();
    });
    assert!(matches!(
        import_dashboard_json(&unknown_metric),
        Err(DashboardTransferError::InvalidJson(_))
    ));

    let unknown_top_field = mutated_json(&document, |value| {
        value["replace"] = true.into();
    });
    assert!(matches!(
        import_dashboard_json(&unknown_top_field),
        Err(DashboardTransferError::InvalidJson(_))
    ));

    let oversized = " ".repeat(MAX_DASHBOARD_DOCUMENT_BYTES + 1);
    assert_eq!(
        import_dashboard_json(&oversized),
        Err(DashboardTransferError::DocumentTooLarge {
            bytes: MAX_DASHBOARD_DOCUMENT_BYTES + 1,
            max: MAX_DASHBOARD_DOCUMENT_BYTES,
        })
    );

    let duplicate_page = mutated_json(&document, |value| {
        let page = value["pages"][0].clone();
        value["pages"]
            .as_array_mut()
            .expect("pages array")
            .push(page);
    });
    assert!(matches!(
        import_dashboard_json(&duplicate_page),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::DuplicateId { scope: "page", .. }
        ))
    ));

    let duplicate_section = mutated_json(&document, |value| {
        let section = value["pages"][0]["sections"][0].clone();
        value["pages"][0]["sections"]
            .as_array_mut()
            .expect("sections array")
            .push(section);
    });
    assert!(matches!(
        import_dashboard_json(&duplicate_section),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::DuplicateId {
                scope: "section",
                ..
            }
        ))
    ));

    let duplicate_card = mutated_json(&document, |value| {
        let card = value["pages"][0]["sections"][0]["cards"][0].clone();
        value["pages"][0]["sections"][0]["cards"]
            .as_array_mut()
            .expect("cards array")
            .push(card);
    });
    assert!(matches!(
        import_dashboard_json(&duplicate_card),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::DuplicateId { scope: "card", .. }
        ))
    ));

    let bad_path = mutated_json(&document, |value| {
        value["pages"][0]["id"] = "../escape".into();
    });
    assert!(matches!(
        import_dashboard_json(&bad_path),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidToken {
                scope: "page",
                field: "id",
                ..
            }
        ))
    ));

    let bad_label = mutated_json(&document, |value| {
        value["preset"] = serde_json::json!({
            "id": "community.example",
            "title_key": "dashboard.preset.example.title",
            "author_label": "https://example.invalid/package"
        });
    });
    assert!(matches!(
        import_dashboard_json(&bad_label),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidPresetMetadata {
                field: "author_label",
                ..
            }
        ))
    ));

    let long_label = mutated_json(&document, |value| {
        value["preset"] = serde_json::json!({
            "id": "community.example",
            "title_key": "dashboard.preset.example.title",
            "author_label": "x".repeat(MAX_DASHBOARD_PRESET_LABEL_CHARS + 1)
        });
    });
    assert!(matches!(
        import_dashboard_json(&long_label),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidPresetMetadata {
                field: "author_label",
                ..
            }
        ))
    ));
}

#[test]
fn invalid_metric_references_are_rejected() {
    let document = minimal_document();

    let wrong_unit = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["unit"] = "bytes".into();
    });
    assert!(matches!(
        import_dashboard_json(&wrong_unit),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "unit does not match metric",
                ..
            }
        ))
    ));

    let inverted_range = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["range"] =
            serde_json::json!({"min": 80.0, "max": 20.0});
    });
    assert!(matches!(
        import_dashboard_json(&inverted_range),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "range min must be less than max",
                ..
            }
        ))
    ));

    let partial_range = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["range"] =
            serde_json::json!({"min": 0.0});
    });
    assert!(matches!(
        import_dashboard_json(&partial_range),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "range must provide both min and max or neither",
                ..
            }
        ))
    ));

    let log_auto = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["range"] = serde_json::json!({});
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["scale"] = "logarithmic".into();
    });
    assert!(matches!(
        import_dashboard_json(&log_auto),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "logarithmic scale requires a fixed positive range",
                ..
            }
        ))
    ));

    let precision = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["format"]["precision"] = 9.into();
    });
    assert!(matches!(
        import_dashboard_json(&precision),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "format precision exceeds limit",
                ..
            }
        ))
    ));

    let unsupported_series = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["series"] = "per_process".into();
    });
    assert!(matches!(
        import_dashboard_json(&unsupported_series),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "series scope is not supported by metric",
                ..
            }
        ))
    ));
}

#[test]
fn legacy_v1_migrates_and_version_errors_are_typed() {
    let v1 = legacy_v1_json();
    let import = parse_dashboard_document(&v1).expect("v1 migrates");
    assert_eq!(import.migrated_from, Some(1));
    let page = &import.document.pages[0];
    assert_eq!(page.grid, DashboardGrid::new(6, 12));
    assert_eq!(page.sections[0].cards[0].kind, DashboardCardKind::Line);
    assert_eq!(
        page.sections[0].cards[0].metric,
        DashboardMetricRef::new(DashboardMetric::CpuUsagePercent)
    );
    assert_eq!(import.document.preset, None);
    let exported = export_dashboard_json(&import.document).expect("migrated export");
    assert!(exported.contains("\"schema_version\": 2"));
    let reimported = parse_dashboard_document(&exported).expect("v2 import");
    assert_eq!(reimported.migrated_from, None);
    assert_eq!(reimported.document, import.document);

    let current = export_dashboard_json(&minimal_document()).expect("current export");
    let mut future_value: serde_json::Value =
        serde_json::from_str(&current).expect("valid JSON value");
    future_value["schema_version"] = 3.into();
    let future = serde_json::to_string(&future_value).expect("future JSON");
    assert_eq!(
        import_dashboard_json(&future),
        Err(DashboardTransferError::UnsupportedVersion { found: 3 })
    );

    let mut legacy_future: serde_json::Value =
        serde_json::from_str(&v1).expect("valid v1 JSON value");
    legacy_future["version"] = 0.into();
    let legacy_future = serde_json::to_string(&legacy_future).expect("legacy future JSON");
    assert_eq!(
        import_dashboard_json(&legacy_future),
        Err(DashboardTransferError::UnsupportedVersion { found: 0 })
    );

    let mut foreign_schema: serde_json::Value =
        serde_json::from_str(&current).expect("valid JSON value");
    foreign_schema["schema"] = "taskforest.something-else".into();
    let foreign = serde_json::to_string(&foreign_schema).expect("foreign JSON");
    assert_eq!(
        import_dashboard_json(&foreign),
        Err(DashboardTransferError::UnsupportedSchema(
            "taskforest.something-else".to_owned()
        ))
    );

    assert!(matches!(
        import_dashboard_json("{"),
        Err(DashboardTransferError::InvalidJson(_))
    ));

    let mut missing_version: serde_json::Value =
        serde_json::from_str(&current).expect("valid JSON value");
    missing_version
        .as_object_mut()
        .expect("object")
        .remove("schema_version");
    let missing = serde_json::to_string(&missing_version).expect("missing version JSON");
    assert!(matches!(
        import_dashboard_json(&missing),
        Err(DashboardTransferError::InvalidJson(_))
    ));

    let mut both_versions: serde_json::Value =
        serde_json::from_str(&current).expect("valid JSON value");
    both_versions["version"] = 1.into();
    let both = serde_json::to_string(&both_versions).expect("both versions JSON");
    assert!(matches!(
        import_dashboard_json(&both),
        Err(DashboardTransferError::InvalidJson(_))
    ));

    let unknown_legacy_metric = v1.replace("cpu_usage_percent", "unknown_metric");
    assert!(matches!(
        import_dashboard_json(&unknown_legacy_metric),
        Err(DashboardTransferError::Validation(
            DashboardValidationError::InvalidMetricReference {
                reason: "unknown legacy metric id",
                ..
            }
        ))
    ));

    let legacy_with_script = v1.replace(
        "\"version\": 1,",
        "\"version\": 1, \"script\": \"alert(1)\",",
    );
    assert!(matches!(
        import_dashboard_json(&legacy_with_script),
        Err(DashboardTransferError::InvalidJson(_))
    ));
}

#[test]
fn builtin_presets_are_valid_ordered_and_deterministic() {
    let presets = builtin_dashboard_presets();
    assert_eq!(presets.len(), BuiltinDashboardPreset::ALL.len());
    assert_eq!(
        BuiltinDashboardPreset::ALL.map(BuiltinDashboardPreset::stable_id),
        ["overview", "gaming", "compilation", "server", "battery"]
    );
    let again = builtin_dashboard_presets();
    assert_eq!(presets, again);

    let mut kinds = std::collections::BTreeSet::new();
    for (index, preset) in BuiltinDashboardPreset::ALL.into_iter().enumerate() {
        assert_eq!(
            BuiltinDashboardPreset::from_stable_id(preset.stable_id()),
            Some(preset)
        );
        let document = &presets[index];
        document.validate().expect("built-in preset validates");
        assert_eq!(document, &preset.document());
        assert_eq!(document.pages, vec![preset.page()]);
        let metadata = document.preset.as_ref().expect("preset metadata");
        assert_eq!(metadata.id, preset.stable_id());
        assert_eq!(metadata.title_key, preset.title_key());
        assert!(metadata.author_label.is_none());
        assert!(metadata.title_key.starts_with("dashboard.preset."));
        for page in &document.pages {
            assert_eq!(page.id, format!("preset.{}", preset.stable_id()));
            assert_eq!(page.title_key, preset.title_key());
            for section in &page.sections {
                assert!(section.title_key.starts_with("dashboard.preset."));
                for card in &section.cards {
                    assert!(card.title_key.starts_with("dashboard.card."));
                    kinds.insert(card.kind);
                }
            }
        }
        let json = export_dashboard_json(document).expect("preset export");
        assert_eq!(
            import_dashboard_json(&json).expect("preset import"),
            *document
        );
    }
    assert_eq!(kinds.len(), DashboardCardKind::ALL.len());
    for kind in DashboardCardKind::ALL {
        assert!(kinds.contains(&kind));
    }

    let has_metric = |preset: BuiltinDashboardPreset, metric: DashboardMetric| {
        preset
            .page()
            .sections
            .iter()
            .flat_map(|section| section.cards.iter())
            .any(|card| card.metric.metric == metric)
    };
    assert!(has_metric(
        BuiltinDashboardPreset::Overview,
        DashboardMetric::CpuUsagePercent
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Overview,
        DashboardMetric::MemoryUsedPercent
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Overview,
        DashboardMetric::NetworkRxBytesPerSecond
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Gaming,
        DashboardMetric::GpuUsagePercent
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Gaming,
        DashboardMetric::GpuTemperatureCelsius
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Compilation,
        DashboardMetric::CpuUsagePercent
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Compilation,
        DashboardMetric::DiskWriteBytesPerSecond
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Server,
        DashboardMetric::DiskUsedPercent
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Server,
        DashboardMetric::MemoryUsedBytes
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Battery,
        DashboardMetric::BatteryPercent
    ));
    assert!(has_metric(
        BuiltinDashboardPreset::Battery,
        DashboardMetric::BatteryPowerWatts
    ));
}

#[test]
fn layout_bounds_overlap_and_caps_are_enforced() {
    minimal_page().validate().expect("minimal page valid");

    let mut zero_rows = minimal_page();
    zero_rows.grid.rows = 0;
    assert!(matches!(
        zero_rows.validate(),
        Err(DashboardValidationError::InvalidGrid { .. })
    ));

    let mut too_wide = minimal_page();
    too_wide.grid.columns = MAX_DASHBOARD_GRID_COLUMNS + 1;
    assert!(matches!(
        too_wide.validate(),
        Err(DashboardValidationError::InvalidGrid { .. })
    ));

    let mut too_tall = minimal_page();
    too_tall.grid.rows = MAX_DASHBOARD_GRID_ROWS + 1;
    assert!(matches!(
        too_tall.validate(),
        Err(DashboardValidationError::InvalidGrid { .. })
    ));

    let mut section_bounds = minimal_page();
    section_bounds.sections[0].placement = DashboardPlacement::new(5, 0, 2, 6);
    assert!(matches!(
        section_bounds.validate(),
        Err(DashboardValidationError::PlacementOutOfBounds {
            scope: "section",
            ..
        })
    ));

    let mut section_overlap = minimal_page();
    section_overlap.sections.push(DashboardSection {
        id: "section.other".to_owned(),
        title_key: "dashboard.section.other.title".to_owned(),
        placement: DashboardPlacement::new(2, 0, 2, 6),
        cards: vec![card_named(
            "other.card",
            DashboardPlacement::new(0, 0, 1, 1),
        )],
    });
    assert!(matches!(
        section_overlap.validate(),
        Err(DashboardValidationError::PlacementOverlap {
            scope: "section",
            first: 0,
            second: 1,
            ..
        })
    ));

    let mut zero_span = minimal_page();
    zero_span.sections[0].cards[0].placement = DashboardPlacement::new(0, 0, 0, 3);
    assert!(matches!(
        zero_span.validate(),
        Err(DashboardValidationError::InvalidPlacement { scope: "card", .. })
    ));

    let mut card_bounds = minimal_page();
    card_bounds.sections[0].cards[0].placement = DashboardPlacement::new(0, 4, 2, 3);
    assert!(matches!(
        card_bounds.validate(),
        Err(DashboardValidationError::PlacementOutOfBounds { scope: "card", .. })
    ));

    let mut card_overlap = minimal_page();
    card_overlap.sections[0]
        .cards
        .push(card_named("cpu.other", DashboardPlacement::new(1, 2, 2, 3)));
    assert!(matches!(
        card_overlap.validate(),
        Err(DashboardValidationError::PlacementOverlap {
            scope: "card",
            first: 0,
            second: 1,
            ..
        })
    ));

    let adjacent_a = DashboardPlacement::new(0, 0, 2, 2);
    let adjacent_b = DashboardPlacement::new(0, 2, 2, 2);
    assert!(!adjacent_a.overlaps(&adjacent_b));
    assert!(adjacent_a.overlaps(&DashboardPlacement::new(1, 1, 2, 2)));

    let mut too_many_sections = minimal_page();
    too_many_sections.sections = (0..=MAX_DASHBOARD_SECTIONS_PER_PAGE)
        .map(|index| DashboardSection {
            id: format!("section.{index}"),
            title_key: "dashboard.section.dense.title".to_owned(),
            placement: DashboardPlacement::new(0, 0, 1, 1),
            cards: Vec::new(),
        })
        .collect();
    assert!(matches!(
        too_many_sections.validate(),
        Err(DashboardValidationError::TooManySections { .. })
    ));

    let mut too_many_in_section = minimal_page();
    too_many_in_section.sections[0].placement = DashboardPlacement::new(0, 0, 4, 6);
    too_many_in_section.sections[0].cards = (0..=MAX_DASHBOARD_CARDS_PER_SECTION)
        .map(|index| {
            card_named(
                &format!("card.{index}"),
                DashboardPlacement::new(0, 0, 1, 1),
            )
        })
        .collect();
    assert!(matches!(
        too_many_in_section.validate(),
        Err(DashboardValidationError::TooManyCardsInSection { .. })
    ));

    let mut too_many_on_page = dense_page();
    assert!(matches!(
        too_many_on_page.validate(),
        Err(DashboardValidationError::TooManyCardsInPage {
            count: 56,
            max: MAX_DASHBOARD_CARDS_PER_PAGE,
            ..
        })
    ));
    // Keep the helper exercised as a valid layout once trimmed to the page cap.
    too_many_on_page.sections.truncate(4);
    too_many_on_page
        .validate()
        .expect("trimmed dense page valid");
}

fn dense_page() -> DashboardPage {
    let mut sections = Vec::new();
    for section_index in 0..8_u16 {
        let mut cards = Vec::new();
        for column in 0..4_u16 {
            cards.push(card_named(
                &format!("s{section_index}.c{column}"),
                DashboardPlacement::new(0, column * 3, 1, 3),
            ));
        }
        for column in 0..3_u16 {
            cards.push(card_named(
                &format!("s{section_index}.c{}", column + 4),
                DashboardPlacement::new(1, column * 4, 1, 4),
            ));
        }
        sections.push(DashboardSection {
            id: format!("section.{section_index}"),
            title_key: "dashboard.section.dense.title".to_owned(),
            placement: DashboardPlacement::new(section_index * 3, 0, 3, 12),
            cards,
        });
    }
    DashboardPage {
        id: "page.dense".to_owned(),
        title_key: "dashboard.page.dense.title".to_owned(),
        grid: DashboardGrid::new(24, 12),
        sections,
    }
}

#[test]
fn card_binding_keeps_unavailable_state_typed_and_never_zero() {
    let card = minimal_card();
    let binding = card.binding();
    assert_eq!(binding.metric_id(), "cpu_usage_percent");
    assert_eq!(binding.unit, DashboardUnit::Percent);
    assert_eq!(binding.metric, DashboardMetric::CpuUsagePercent);

    for evidence in DiagnosticEvidenceState::ALL {
        let state = DashboardDataState::from(evidence);
        assert_eq!(state.stable_code(), evidence.stable_code());
        assert_eq!(state.is_observed(), evidence.is_observed());
        assert_eq!(DiagnosticEvidenceState::from(state), evidence);
    }
    assert_eq!(
        DashboardDataState::ALL
            .into_iter()
            .map(DashboardDataState::stable_code)
            .collect::<Vec<_>>(),
        DiagnosticEvidenceState::ALL
            .into_iter()
            .map(DiagnosticEvidenceState::stable_code)
            .collect::<Vec<_>>()
    );

    for evidence in [
        DiagnosticEvidenceState::MissingObservation,
        DiagnosticEvidenceState::PermissionDenied,
        DiagnosticEvidenceState::Unsupported,
        DiagnosticEvidenceState::ExternalBlocked,
    ] {
        let panel = DashboardPanelData::unavailable(&card, evidence).expect("typed unavailable");
        assert_eq!(panel.state, DashboardDataState::from(evidence));
        assert_eq!(panel.evidence_state(), evidence);
        assert_eq!(panel.reading(), None);
        assert!(panel.reading.is_none());
        assert!(!panel.has_reading());
    }
    let missing =
        DashboardPanelData::unavailable(&card, DiagnosticEvidenceState::MissingObservation)
            .expect("missing");
    assert_eq!(missing.state, DashboardDataState::MissingObservation);
    assert_eq!(missing.state.stable_code(), "missing_observation");
    assert_eq!(missing.card_id, "cpu");

    assert_eq!(
        DashboardPanelData::from_evidence(
            &card,
            DiagnosticEvidenceState::MissingObservation,
            Some(DashboardMetricValue::Percent(0.0)),
            Vec::new(),
        ),
        Err(DashboardDataError::UnavailableCarriesReading)
    );
    assert_eq!(
        DashboardPanelData::from_evidence(
            &card,
            DiagnosticEvidenceState::Observed,
            None,
            Vec::new(),
        ),
        Err(DashboardDataError::ObservedRequiresReading)
    );
    assert_eq!(
        DashboardPanelData::observed(&card, DashboardMetricValue::Bytes(0), Vec::new()),
        Err(DashboardDataError::UnitMismatch {
            expected: DashboardUnit::Percent,
            actual: DashboardUnit::Bytes,
        })
    );
    assert_eq!(
        DashboardPanelData::observed(&card, DashboardMetricValue::Percent(f64::NAN), Vec::new()),
        Err(DashboardDataError::InvalidReading(
            "floating-point reading must be finite"
        ))
    );

    let points = vec![
        DashboardSeriesPoint::measured(1_000, DashboardMetricValue::Percent(25.0)),
        DashboardSeriesPoint::gap(2_000),
        DashboardSeriesPoint::measured(3_000, DashboardMetricValue::Percent(50.0)),
    ];
    let panel =
        DashboardPanelData::observed(&card, DashboardMetricValue::Percent(50.0), points.clone())
            .expect("observed panel");
    assert!(panel.has_reading());
    assert_eq!(panel.reading(), Some(&DashboardMetricValue::Percent(50.0)));
    assert_eq!(panel.evidence_state(), DiagnosticEvidenceState::Observed);
    assert_eq!(panel.points[1], DashboardSeriesPoint::gap(2_000));
    assert_eq!(panel.points[1].reading, None);

    let wrong_point = vec![DashboardSeriesPoint::measured(
        1_000,
        DashboardMetricValue::Count(1),
    )];
    assert_eq!(
        DashboardPanelData::observed(&card, DashboardMetricValue::Percent(10.0), wrong_point),
        Err(DashboardDataError::UnitMismatch {
            expected: DashboardUnit::Percent,
            actual: DashboardUnit::Count,
        })
    );
    let too_many_points = vec![DashboardSeriesPoint::gap(0); MAX_DASHBOARD_PANEL_SERIES_POINTS + 1];
    assert!(matches!(
        DashboardPanelData::observed(&card, DashboardMetricValue::Percent(10.0), too_many_points),
        Err(DashboardDataError::TooManySeriesPoints { .. })
    ));
}

#[test]
fn script_command_and_url_fields_are_never_accepted() {
    let document = minimal_document();
    for field in ["script", "command", "exec", "eval", "url", "shell"] {
        let json = mutated_json(&document, |value| {
            value[field] = "rm -rf /".into();
        });
        assert!(
            matches!(
                import_dashboard_json(&json),
                Err(DashboardTransferError::InvalidJson(_))
            ),
            "top-level field {field} must be rejected"
        );
    }
    let card_script = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["script"] = "alert(1)".into();
    });
    assert!(matches!(
        import_dashboard_json(&card_script),
        Err(DashboardTransferError::InvalidJson(_))
    ));
    let metric_eval = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["cards"][0]["metric"]["eval"] = "1+1".into();
    });
    assert!(matches!(
        import_dashboard_json(&metric_eval),
        Err(DashboardTransferError::InvalidJson(_))
    ));
    let section_url = mutated_json(&document, |value| {
        value["pages"][0]["sections"][0]["url"] = "https://example.invalid".into();
    });
    assert!(matches!(
        import_dashboard_json(&section_url),
        Err(DashboardTransferError::InvalidJson(_))
    ));
    let preset_url = mutated_json(&document, |value| {
        value["preset"] = serde_json::json!({
            "id": "community.example",
            "title_key": "dashboard.preset.example.title",
            "url": "https://example.invalid"
        });
    });
    assert!(matches!(
        import_dashboard_json(&preset_url),
        Err(DashboardTransferError::InvalidJson(_))
    ));
}

#[test]
fn metric_and_card_kind_vocabularies_are_closed_and_stable() {
    for metric in DashboardMetric::ALL {
        assert!(!metric.stable_id().is_empty());
        assert!(metric.stable_id().chars().count() <= MAX_DASHBOARD_ID_CHARS);
        assert_eq!(
            DashboardMetric::from_stable_id(metric.stable_id()),
            Some(metric)
        );
        let reference = DashboardMetricRef::new(metric);
        assert_eq!(reference.metric_id(), metric.stable_id());
        assert_eq!(reference.unit, metric.expected_unit());
    }
    for kind in DashboardCardKind::ALL {
        assert_eq!(
            serde_json::to_string(&kind).expect("kind"),
            format!("\"{}\"", kind.stable_code())
        );
    }
    for aggregation in DashboardAggregation::ALL {
        assert_eq!(
            aggregation.stable_code(),
            serde_json::to_value(aggregation)
                .expect("value")
                .as_str()
                .expect("string")
        );
    }
    for series in DashboardSeries::ALL {
        assert_eq!(
            series.stable_code(),
            serde_json::to_value(series)
                .expect("value")
                .as_str()
                .expect("string")
        );
    }
    for unit in DashboardUnit::ALL {
        assert_eq!(
            unit.stable_code(),
            serde_json::to_value(unit)
                .expect("value")
                .as_str()
                .expect("string")
        );
    }
}
