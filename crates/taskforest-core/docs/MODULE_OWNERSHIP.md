# Module ownership

Beyond the README module map, these ownership facts apply:

- `src/core/metrics/` owns domain measurements and availability joins.
- `src/core/config/sidebar.rs` owns deterministic ordering, per-device visibility
  precedence and bounded preference normalization across all frontend renderers.
- `src/core/history.rs` emits portable, delimiter-safe and case-injective series
  names. Its private external-token decoder immediately produces current
  identities; renderers and persistence writers never carry external spellings.
- `src/core/process/`, `src/core/services/`, `src/core/startup/` and
  `src/core/export/` own typed product facts.
- `src/core/structured_export/` owns the bounded, versioned machine-readable
  encoders: typed CSV/JSONL tables with formula-injection neutralization and
  honest missing states, and pure deterministic chart SVG/PNG rendering.
- `src/core/on_demand_diagnostics.rs` owns bounded sampling requests, default
  redaction, diagnostic report truncation states and confirmed core-dump plans
  (no OS write); `src/core/file_occupation.rs` owns read-only reverse lookup,
  locks and deleted-but-held ghost matching; `src/core/accelerator_attribution.rs`
  owns per-process GPU/NPU engine and memory attribution. Absent hardware,
  permission denials and partial scans stay typed, never fabricated zeroes or
  empty success.
- `src/core/leak_heuristic.rs` owns sustained resource-growth leak heuristics:
  bounded sample windows, gap-aware classification and explainable evidence;
  plateau/decline and insufficient samples are typed non-findings, never a
  fabricated health score.
- `src/core/process_automation.rs` owns typed per-program automation rules:
  exact executable-path matching, default-off consent, deterministic conflict
  precedence, dry-run plans, undo and bounded retry.
- `src/core/resource_budget.rs` owns per-application budget specifications,
  explicit consent, apply/release receipts and platform support matrix; the
  Linux cgroup-v2 planning seam lives in `taskmanager-platform-linux`.
- `src/core/batch_operations/` owns compound query AST/evaluation, exact
  multi-selection reconciliation, batch action plans with partial failure and
  core-topology affinity plans.
- `src/core/alert_routing/` owns severity routes, silence windows, dedupe,
  bounded escalation, recovery and redacted delivery adapter receipts.
- `src/core/history_retention/` owns hot/warm/cold retention, gap-preserving
  compaction and corrupt-segment isolation; `src/core/snapshot_schedule.rs`
  owns the pure due-run planner with timezone/DST policies and typed receipts.
- `src/core/resident_monitor/` owns always-on monitor config, consent,
  redacted projection and resource budget; `src/core/custom_dashboard/` owns
  typed dashboard pages, layouts, built-in presets and versioned import/export.
- `src/core/dangerous_actions/` owns confirmed service/startup dangerous
  actions with backup capture, rollback verification and bounded audit;
  `src/core/container_inventory/` owns runtime-separated container/sandbox
  facts, alerts and export rows.
- `src/core/mcp_service/` and `src/core/local_web_dashboard.rs` own the
  default-off local read-only server contracts (ADR-067): explicit whitelist,
  loopback-only validation, redaction, bounded requests and audit.
- `src/core/resilience.rs` owns single-instance, crash-recovery and
  upgrade/downgrade safety; `src/core/remote_host.rs` owns the ADR-072
  read-only remote-host and multi-host inventory contract;
  `src/core/startup_extensions.rs` owns extended startup inventory sources.
- `src/core/system_entry.rs` owns the ADR-069 Windows system-entry contract:
  reversible Task Manager replacement with observed post-state verification,
  typed hotkey registration, bounded run-new-task argv validation and
  explorer-restart plans with exact identity, consent and bounded audit.
- `src/core/energy_facts.rs` owns macOS per-process energy and sensor facts
  (Energy Impact, wakeups, 12-hour power aggregate, App Nap, Preventing Sleep,
  GPU History and Content Caching activity) with exact identity binding and
  typed availability; the macOS fixture seam lives in
  `taskmanager-platform-macos::provider::energy_facts`.
- `src/core/macos_process_facts.rs` owns macOS open-file descriptors, socket
  endpoints/connection ownership and file locks with exact PID + start-token
  binding, typed partial/permission/system-restricted outcomes, and pure
  projections into `file_occupation` / `port_browser`; the fixture seam lives
  in `taskmanager-platform-macos::provider::process::file_socket_facts`.
- `src/core/process/collateral.rs` owns the ONE tree closure: the frozen
  collateral view (root, members, depth) and the execution order are two
  projections of that single walk, so a confirmation can never disagree
  with what will be executed. A frontend renders the frozen rows and never
  re-reads the live rows.
- `src/core/metrics/sample.rs` owns the measured sample: a value, the instant
  the observation was MEASURED, and the acceptance time. The acceptance time
  is never relabelled as the sampling time, and a sample without a
  measurement instant is a gap, not a zero.
- `src/core/process_telemetry/quota.rs` owns the container's DECLARED
  ceilings. Absent means undeclared (never zero); an unreadable declaration
  is a typed failure with every dimension absent. A frontend never derives
  a limit from an unrelated measurement.
- `src/core/startup/timeline.rs` owns the per-phase boot split; a phase that
  was not measured stays absent, and the measured total counts the measured
  phases only.
- `src/core/metrics/disk.rs` owns the partition ↔ filesystem link: the
  association is made once in the contract, so no frontend matches
  mount-point strings, and the SMART remediation hint travels with the
  disk fact (the frontend composes no command).
- `src/core/alerts/` owns alert rules, active-set transitions and the bounded,
  versioned event export; event history is session-local domain state, not a
  renderer cache.
- `src/core/percent.rs` owns the ONE percent spelling: a level (a magnitude on
  a fixed 0..=100 scale) reads as a whole percent, a rate (a value whose tenth
  carries the fact) reads with one decimal. The absence of a measurement is
  not decided here — the presentation layer owns the absence-aware readouts.
- `src/core.rs` is the owner module index and `src/lib.rs` contains only the
  core crate's own aggregate API, never a cross-layer forwarding facade;
  consumers should prefer the explicit domain module that owns each fact.
  Pure behavior belongs in nearby tests.

## Local time rules

`time::LocalTimeRules` validates bounded TZif into typed offset/DST
transitions. Variable rules carry an explicit last-transition horizon; a
projection beyond that horizon is unavailable because POSIX-footer recurrence
is not yet parsed. `LocalTimeRulesObservation` distinguishes current rules
from provider failure; its cache key holds the cheap-cloned full rule value,
so semantic equality is the only reuse and change authority.
