//! test-intent: behavior
//!
//! Behavior of structured CSV/JSONL encoders, typed missing states, bounds,
//! and core projection tables.

use serde_json::Value;
use taskforest_core::core::FailureKind;
use taskforest_core::core::ScalarObservation;
use taskforest_core::core::diagnostic_workbench::DiagnosticEvidenceState;
use taskforest_core::core::history::{
    HistoricalSample, HistoricalSeries, HistoryMetric, HistorySeriesKey,
};
use taskforest_core::core::process::{ProcessItem, ProcessScalarObservations};
use taskforest_core::core::services::{ServiceItem, ServiceScope, ServiceStatus};
use taskforest_core::core::startup::{
    StartupControlPolicy, StartupEntry, StartupEntryId, StartupEntryLocator, StartupImpact,
    StartupImpactEvidence, StartupImpactUnknownReason, StartupScope, StartupSource,
};
use taskforest_core::core::structured_export::{
    CSV_SCHEMA_ID, ExportCell, ExportColumn, ExportMissing, ExportTable, ExportUnit,
    ExportValueKind, JSONL_SCHEMA_ID, MAX_EXPORT_FIELD_CHARS, MAX_EXPORT_ROWS,
    STRUCTURED_EXPORT_SCHEMA_VERSION, StructuredExportError, encode_csv, encode_csv_with_limit,
    encode_jsonl, encode_jsonl_with_limit, history_table, processes_table, services_table,
    startup_table,
};

fn table_with_rows(columns: Vec<ExportColumn>, rows: Vec<Vec<ExportCell>>) -> ExportTable {
    ExportTable::from_rows(columns, rows).expect("valid test table")
}

fn simple_table() -> ExportTable {
    table_with_rows(
        vec![
            ExportColumn::timestamp(),
            ExportColumn::new("label", ExportUnit::Unitless, ExportValueKind::Text),
            ExportColumn::new("delta", ExportUnit::Unitless, ExportValueKind::Integer),
            ExportColumn::new("ratio", ExportUnit::Percent, ExportValueKind::Real),
            ExportColumn::new("flag", ExportUnit::Unitless, ExportValueKind::Bool),
            ExportColumn::new("note", ExportUnit::Unitless, ExportValueKind::Text),
        ],
        vec![
            vec![
                ExportCell::unsigned(1_000),
                ExportCell::text("=SUM(A1)"),
                ExportCell::integer(-5),
                ExportCell::real(-1.5),
                ExportCell::boolean(true),
                ExportCell::text(""),
            ],
            vec![
                ExportCell::unsigned(2_000),
                ExportCell::text("+cmd"),
                ExportCell::integer(0),
                ExportCell::real(0.0),
                ExportCell::boolean(false),
                ExportCell::missing(ExportMissing::UNSUPPORTED),
            ],
        ],
    )
}

#[test]
fn csv_neutralizes_formula_prefixes_and_preserves_typed_numbers() {
    let csv = encode_csv(&simple_table()).expect("encode csv");
    assert_eq!(
        csv,
        "timestamp_ms,label,delta,ratio,flag,note\n\
         1000,'=SUM(A1),-5,-1.5,true,\"\"\n\
         2000,'+cmd,0,0,false,\n"
    );

    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("label", ExportUnit::Unitless, ExportValueKind::Text),
    ];
    let triggers = [
        ("=x", "1000,'=x\n"),
        ("+x", "1000,'+x\n"),
        ("-x", "1000,'-x\n"),
        ("@x", "1000,'@x\n"),
        ("\tx", "1000,'\tx\n"),
        ("\rx", "1000,\"'\rx\"\n"),
    ];
    for (index, (value, expected_line)) in triggers.iter().enumerate() {
        let table = table_with_rows(
            columns.clone(),
            vec![vec![ExportCell::unsigned(1_000), ExportCell::text(*value)]],
        );
        let encoded = encode_csv(&table).expect("encode trigger");
        assert!(
            encoded.contains(*expected_line),
            "trigger {index} must be neutralized: {encoded:?}"
        );
    }
}

#[test]
fn csv_quotes_rfc4180_and_preserves_utf8() {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
    ];
    let rows = vec![
        vec![ExportCell::unsigned(1), ExportCell::text("a,b")],
        vec![ExportCell::unsigned(1), ExportCell::text("say \"hi\"")],
        vec![ExportCell::unsigned(1), ExportCell::text("line\nbreak")],
        vec![ExportCell::unsigned(1), ExportCell::text("café 微")],
        vec![ExportCell::unsigned(1), ExportCell::text("")],
    ];
    let table = table_with_rows(columns, rows);
    let csv = encode_csv(&table).expect("encode csv");
    assert!(csv.contains("1,\"a,b\"\n"));
    assert!(csv.contains("1,\"say \"\"hi\"\"\"\n"));
    assert!(csv.contains("1,\"line\nbreak\"\n"));
    assert!(csv.contains("1,café 微\n"));
    assert!(csv.contains("1,\"\"\n"));
    assert_eq!(csv, encode_csv(&table).expect("deterministic csv"));
}

#[test]
fn jsonl_is_self_describing_and_escapes_every_string() {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
        ExportColumn::new("cpu_percent", ExportUnit::Percent, ExportValueKind::Real),
        ExportColumn::new("memory_bytes", ExportUnit::Bytes, ExportValueKind::Unsigned),
        ExportColumn::new("enabled", ExportUnit::Unitless, ExportValueKind::Bool),
        ExportColumn::new("absent", ExportUnit::Unitless, ExportValueKind::Text),
    ];
    let hostile = "a\"b\\c\n\t\u{0001} café 微";
    let table = table_with_rows(
        columns,
        vec![
            vec![
                ExportCell::unsigned(1_000),
                ExportCell::text(hostile),
                ExportCell::real(42.5),
                ExportCell::unsigned(1_024),
                ExportCell::boolean(true),
                ExportCell::missing(ExportMissing::MISSING_OBSERVATION),
            ],
            vec![
                ExportCell::unsigned(2_000),
                ExportCell::text("ok"),
                ExportCell::missing(ExportMissing::PERMISSION_DENIED),
                ExportCell::unsigned(0),
                ExportCell::boolean(false),
                ExportCell::missing(ExportMissing::UNSUPPORTED),
            ],
        ],
    );
    let jsonl = encode_jsonl(&table).expect("encode jsonl");
    assert_eq!(jsonl, encode_jsonl(&table).expect("deterministic jsonl"));
    assert!(!jsonl.contains('\u{0001}'));
    assert!(jsonl.contains("\\u0001"));
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 3);

    let schema: Value = serde_json::from_str(lines[0]).expect("schema JSON");
    assert_eq!(schema["record"], "schema");
    assert_eq!(schema["schema"], JSONL_SCHEMA_ID);
    assert_eq!(schema["schema_version"], STRUCTURED_EXPORT_SCHEMA_VERSION);
    assert_eq!(schema["timestamp_unit"], "unix_ms");
    let schema_columns = schema["columns"].as_array().expect("columns array");
    assert_eq!(schema_columns.len(), 6);
    assert_eq!(
        schema_columns[0],
        serde_json::json!({"name": "timestamp_ms", "unit": "unix_ms", "kind": "unsigned"})
    );
    assert_eq!(
        schema_columns[2],
        serde_json::json!({"name": "cpu_percent", "unit": "percent", "kind": "real"})
    );

    let row1: Value = serde_json::from_str(lines[1]).expect("row1 JSON");
    assert_eq!(row1["record"], "row");
    assert_eq!(row1["values"]["timestamp_ms"], 1_000);
    assert_eq!(row1["values"]["name"], hostile);
    assert_eq!(row1["values"]["cpu_percent"], 42.5);
    assert_eq!(row1["values"]["memory_bytes"], 1_024);
    assert_eq!(row1["values"]["enabled"], true);
    assert!(row1["values"]["absent"].is_null());
    assert_eq!(
        row1["missing"],
        serde_json::json!({"absent": "missing_observation"})
    );

    let row2: Value = serde_json::from_str(lines[2]).expect("row2 JSON");
    assert!(row2["values"]["cpu_percent"].is_null());
    assert_eq!(row2["values"]["memory_bytes"], 0);
    assert_eq!(
        row2["missing"],
        serde_json::json!({
            "cpu_percent": "permission_denied",
            "absent": "unsupported"
        })
    );
    assert_eq!(CSV_SCHEMA_ID, "taskforest.csv.v1");
}

#[test]
fn missing_values_never_become_zero_in_csv_or_jsonl() {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("value", ExportUnit::Percent, ExportValueKind::Real),
    ];
    let table = table_with_rows(
        columns,
        vec![
            vec![
                ExportCell::unsigned(1_000),
                ExportCell::missing(ExportMissing::UNSUPPORTED),
            ],
            vec![ExportCell::unsigned(2_000), ExportCell::real(0.0)],
        ],
    );
    let csv = encode_csv(&table).expect("csv");
    assert_eq!(csv, "timestamp_ms,value\n1000,\n2000,0\n");
    let jsonl = encode_jsonl(&table).expect("jsonl");
    let lines: Vec<&str> = jsonl.lines().collect();
    let row1: Value = serde_json::from_str(lines[1]).expect("row1");
    let row2: Value = serde_json::from_str(lines[2]).expect("row2");
    assert!(row1["values"]["value"].is_null());
    assert_eq!(row1["missing"]["value"], "unsupported");
    assert_eq!(row2["values"]["value"], 0.0);
    assert_eq!(row2["missing"], serde_json::json!({}));
}

#[test]
fn typed_missing_states_cover_every_non_observed_workbench_state() {
    assert!(ExportMissing::from_state(DiagnosticEvidenceState::Observed).is_none());
    let expected: Vec<_> = DiagnosticEvidenceState::ALL
        .into_iter()
        .filter(|state| !state.is_observed())
        .collect();
    assert_eq!(expected.len(), ExportMissing::ALL.len());
    for (state, missing) in expected.into_iter().zip(ExportMissing::ALL) {
        assert_eq!(missing.state(), state);
        assert_eq!(missing.code(), state.stable_code());
        assert_eq!(
            ExportMissing::from_state(state).map(ExportMissing::code),
            Some(state.stable_code())
        );
    }
}

#[test]
fn limits_and_invalid_inputs_fail_closed_with_typed_codes() {
    assert_eq!(
        ExportTable::new(vec![])
            .expect_err("empty columns")
            .stable_code(),
        "invalid_column_count"
    );
    assert_eq!(
        ExportTable::new(vec![
            ExportColumn::new("a", ExportUnit::Unitless, ExportValueKind::Text),
            ExportColumn::new("a", ExportUnit::Unitless, ExportValueKind::Text),
        ])
        .expect_err("duplicate")
        .stable_code(),
        "duplicate_column_name"
    );
    assert_eq!(
        ExportTable::new(vec![ExportColumn::new(
            "bad name",
            ExportUnit::Unitless,
            ExportValueKind::Text
        )])
        .expect_err("bad name")
        .stable_code(),
        "invalid_column_name"
    );
    assert!(matches!(
        ExportTable::new(vec![ExportColumn::new(
            "timestamp_ms",
            ExportUnit::Percent,
            ExportValueKind::Unsigned
        )]),
        Err(StructuredExportError::InconsistentTimestampColumn { .. })
    ));

    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("value", ExportUnit::Percent, ExportValueKind::Real),
    ];
    let mut table = ExportTable::new(columns).expect("table");
    assert!(matches!(
        table.push_row(vec![ExportCell::unsigned(1)]),
        Err(StructuredExportError::ColumnCountMismatch { .. })
    ));
    assert!(matches!(
        table.push_row(vec![
            ExportCell::unsigned(1),
            ExportCell::text("wrong kind")
        ]),
        Err(StructuredExportError::CellTypeMismatch { .. })
    ));
    assert!(matches!(
        table.push_row(vec![ExportCell::unsigned(1), ExportCell::real(f64::NAN)]),
        Err(StructuredExportError::NonFiniteNumber { .. })
    ));
    let long_text = "x".repeat(MAX_EXPORT_FIELD_CHARS + 1);
    let text_columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
    ];
    let mut text_table = ExportTable::new(text_columns.clone()).expect("text table");
    assert!(matches!(
        text_table.push_row(vec![ExportCell::unsigned(1), ExportCell::text(long_text)]),
        Err(StructuredExportError::FieldTooLong { .. })
    ));
    let many_rows =
        vec![vec![ExportCell::unsigned(1), ExportCell::text("row")]; MAX_EXPORT_ROWS + 1];
    assert!(matches!(
        ExportTable::from_rows(text_columns, many_rows),
        Err(StructuredExportError::TooManyRows { .. })
    ));

    let small = table_with_rows(
        vec![
            ExportColumn::timestamp(),
            ExportColumn::new("value", ExportUnit::Percent, ExportValueKind::Real),
        ],
        vec![vec![ExportCell::unsigned(1), ExportCell::real(1.0)]],
    );
    assert!(matches!(
        encode_csv_with_limit(&small, 8),
        Err(StructuredExportError::OutputLimitExceeded { limit: 8 })
    ));
    assert!(matches!(
        encode_jsonl_with_limit(&small, 8),
        Err(StructuredExportError::OutputLimitExceeded { limit: 8 })
    ));

    let error = StructuredExportError::TooManyRows { count: 2, max: 1 };
    assert_eq!(error.stable_code(), "too_many_rows");
    assert!(!error.to_string().is_empty());
}

#[test]
fn process_table_exports_typed_missing_reason_without_zero_fabrication() {
    let mut process = ProcessItem::new(42, "worker");
    process.apply_scalar_observations(ProcessScalarObservations {
        cpu_percentage: ScalarObservation::unavailable(FailureKind::PermissionDenied),
        memory_bytes: ScalarObservation::available(1_024, 1_000),
        threads: ScalarObservation::available(4, 1_000),
        ..ProcessScalarObservations::default()
    });
    let table = processes_table(5_000, &[process]).expect("process table");
    let jsonl = encode_jsonl(&table).expect("process jsonl");
    let lines: Vec<&str> = jsonl.lines().collect();
    let row: Value = serde_json::from_str(lines[1]).expect("process row");
    assert_eq!(row["values"]["timestamp_ms"], 5_000);
    assert_eq!(row["values"]["pid"], 42);
    assert_eq!(row["values"]["name"], "worker");
    assert!(row["values"]["cpu_percent"].is_null());
    assert_eq!(row["missing"]["cpu_percent"], "permission_denied");
    assert_eq!(row["values"]["memory_bytes"], 1_024);
    assert_eq!(row["values"]["threads"], 4);
    let csv = encode_csv(&table).expect("process csv");
    let header = csv.lines().next().unwrap_or_default();
    assert!(header.contains("cpu_percent"));
    let process_line = csv.lines().nth(1).unwrap_or_default();
    let fields: Vec<&str> = process_line.split(',').collect();
    assert_eq!(fields.get(1), Some(&"42"));
    assert_eq!(fields.get(4), Some(&""), "missing cpu field must be empty");
    assert_eq!(fields.get(5), Some(&"1024"));
}

#[test]
fn service_startup_and_history_tables_keep_typed_columns_and_missing_cells() {
    let mut service = ServiceItem::from_inventory(
        "svc-a",
        "nginx",
        ServiceStatus::Active,
        "web server",
        "loaded",
        "active",
        "running",
    );
    service.scope = Some(ServiceScope::System);
    let services = services_table(1_000, &[service]).expect("services table");
    let service_row: Value = serde_json::from_str(
        encode_jsonl(&services)
            .expect("services jsonl")
            .lines()
            .nth(1)
            .unwrap_or("{}"),
    )
    .expect("service row");
    assert_eq!(service_row["values"]["service_id"], "svc-a");
    assert_eq!(service_row["values"]["scope"], "system");
    assert_eq!(service_row["values"]["status"], "Active");

    let startup_entry = StartupEntry {
        id: StartupEntryId::new("startup-1"),
        name: "agent".into(),
        exec: "/usr/bin/agent".into(),
        enabled: true,
        source: StartupSource::DesktopEntry,
        scope: StartupScope::User,
        control_policy: StartupControlPolicy::Direct,
        locator: StartupEntryLocator::new("agent.desktop"),
        impact: StartupImpact::Medium,
        impact_evidence: StartupImpactEvidence::Unknown {
            reason: StartupImpactUnknownReason::NotInstrumented,
        },
    };
    let startup = startup_table(1_000, &[startup_entry]).expect("startup table");
    let startup_row: Value = serde_json::from_str(
        encode_jsonl(&startup)
            .expect("startup jsonl")
            .lines()
            .nth(1)
            .unwrap_or("{}"),
    )
    .expect("startup row");
    assert_eq!(startup_row["values"]["enabled"], true);
    assert!(startup_row["values"]["impact_duration_ms"].is_null());
    assert_eq!(
        startup_row["missing"]["impact_duration_ms"],
        "missing_observation"
    );

    let series = HistoricalSeries::new(
        HistorySeriesKey::system(HistoryMetric::CpuUsagePct),
        vec![
            HistoricalSample {
                revision: 1,
                completed_at_ms: 2_000,
                measured_at_ms: Some(1_900),
                value: Some(42.0),
            },
            HistoricalSample {
                revision: 2,
                completed_at_ms: 2_500,
                measured_at_ms: None,
                value: None,
            },
        ],
    );
    let history = history_table(&[series]).expect("history table");
    let history_jsonl = encode_jsonl(&history).expect("history jsonl");
    let history_lines: Vec<&str> = history_jsonl.lines().collect();
    let first: Value = serde_json::from_str(history_lines[1]).expect("history row1");
    let gap: Value = serde_json::from_str(history_lines[2]).expect("history row2");
    assert_eq!(first["values"]["timestamp_ms"], 2_000);
    assert_eq!(first["values"]["measured_at_ms"], 1_900);
    assert_eq!(first["values"]["metric"], "cpu-usage-pct");
    assert_eq!(first["values"]["unit"], "percent");
    assert_eq!(first["values"]["series_scope"], "system");
    assert_eq!(first["values"]["value"], 42.0);
    assert!(gap["values"]["measured_at_ms"].is_null());
    assert!(gap["values"]["value"].is_null());
    assert_eq!(
        gap["missing"],
        serde_json::json!({
            "measured_at_ms": "missing_observation",
            "value": "missing_observation"
        })
    );
}

#[test]
fn stream_encoder_writes_headers_without_rows() {
    let columns = vec![
        ExportColumn::timestamp(),
        ExportColumn::new("name", ExportUnit::Unitless, ExportValueKind::Text),
    ];
    let table = ExportTable::new(columns).expect("empty table");
    assert_eq!(encode_csv(&table).expect("csv"), "timestamp_ms,name\n");
    let jsonl = encode_jsonl(&table).expect("jsonl");
    let lines: Vec<&str> = jsonl.lines().collect();
    assert_eq!(lines.len(), 1);
    let schema: Value = serde_json::from_str(lines[0]).expect("schema");
    assert_eq!(schema["schema"], JSONL_SCHEMA_ID);
    assert!(
        schema["columns"]
            .as_array()
            .is_some_and(|columns| columns.len() == 2)
    );
}
