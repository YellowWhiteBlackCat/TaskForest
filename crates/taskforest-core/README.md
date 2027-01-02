# taskforest-core

## Role

Platform-neutral domain facts, availability semantics, identity/lifecycle,
history, configuration and pure shared rules for TaskForest.

## Boundary

Core owns no filesystem, process, command, window, widget, OS path, or native
handle, and it never reads the wall or monotonic clock. Time-dependent rules
receive an explicit timestamp; `time::unix_millis`/`unix_micros` only convert
an injected `SystemTime`. Business code remains `#![forbid(unsafe_code)]`; platform extensions
enter through typed capability models and `Unsupported`/permission outcomes.

`time::LocalTimeRules` validates bounded TZif into typed offset/DST transitions;
details in [`docs/MODULE_OWNERSHIP.md`](docs/MODULE_OWNERSHIP.md).

## Contract and verification

`ScalarObservation`, stable identity, generation, gap-aware history,
formatters, filters, and control vocabulary are canonical here. Pure
functions are deterministic and verified with core tests, wire invariants, and the
platform boundary firewall. Clock tests use fixed supplied instants rather than
host-time plausibility.

Observation value/state fields are private with named constructors; wire DTOs
are the only external-payload ingress and canonicalize immediately. Per-domain
rules live in [`docs/OBSERVATION_SEMANTICS.md`](docs/OBSERVATION_SEMANTICS.md)
and [`docs/WIRE_INGRESS.md`](docs/WIRE_INGRESS.md).

## Module map

```text
src/core.rs                     owner-module index for every fact below
├── metrics/                    domain measurements and availability joins
│   ├── sample.rs               the measured sample: value, measurement instant, gap
│   └── */wire.rs               private ingress DTOs (legacy payloads canonicalize here)
├── process/                    process facts: identity.rs, aggregate.rs, group_aggregate.rs
│   └── collateral.rs           the frozen tree closure: root, members, depth
├── process_telemetry/          per-process GPU/network/resource telemetry facts
│   └── quota.rs                the container's declared cgroup ceilings (absent = undeclared)
├── port_browser.rs             port/connection browser projection and TCP disconnect request validation
├── on_demand_diagnostics.rs    bounded sampling, redacted diagnostic reports and confirmed core-dump plans
├── file_occupation.rs          read-only path reverse lookup, file locks and deleted-but-held ghost audit
├── accelerator_attribution.rs  per-process GPU/NPU engine and memory attribution facts
├── process_batch_history.rs    batched process history snapshots
├── leak_heuristic.rs           sustained resource-growth leak heuristics
├── process_automation.rs       typed process automation rules: dry-run, precedence, audit, undo
├── resource_budget.rs          per-application budget model and lifecycle
├── batch_operations/           batch actions, compound query and core-topology plans
├── alert_routing/              alert routing, silence, dedupe, escalation and delivery audit
├── history_retention/          hot/warm/cold retention, gap-preserving compaction and audit
├── snapshot_schedule.rs        scheduled snapshot/report planner with DST and typed receipts
├── resident_monitor/           always-on monitoring config, consent, projection and budget
├── custom_dashboard/           typed dashboard pages, presets and versioned import/export
├── dangerous_actions/          confirmed service/startup dangerous actions with rollback
├── container_inventory/        container/sandbox inventory, alerts and export rows
├── mcp_service/                local read-only MCP service contract (default off, whitelist, redaction, audit)
├── local_web_dashboard.rs      local read-only web dashboard contract (loopback only, default off)
├── resilience.rs               single-instance, crash recovery and upgrade/downgrade safety
├── remote_host.rs              read-only remote host and multi-host inventory contract
├── startup_extensions.rs       extended startup inventory (timers, cron, launchd, scheduled tasks)
├── energy_facts.rs             macOS per-process energy/sensor facts (Energy Impact, wakeups, 12hr Power, App Nap, Preventing Sleep, GPU History, Cache)
├── macos_process_facts.rs      macOS open files, socket endpoints/connections, file locks and partial-source outcomes
├── system_entry.rs             Windows system entry plans: TM replacement, hotkey, run new task, explorer restart (default off)
├── services/  startup/         service and startup-item facts
│   └── startup/timeline.rs     the per-phase boot split (each phase optional)
├── alerts/                     alert rules, active-set transitions, bounded event export
├── export/                     typed export formatting (CSV and friends)
├── structured_export/          bounded CSV/JSONL and chart SVG/PNG encoders
├── sensors/                    thermal and fan sensor facts
├── smart/                      SMART health, attribute and self-test capability facts
├── time/                       TZif parsing, local time rules, time-zone transitions
├── config/  config.rs          configuration facts and runtime config groups
├── diagnostics/                diagnostic snapshot and bundle facts
├── diagnostic_workbench.rs     shared diagnostic evidence states and export schema descriptors
├── history.rs                  gap-aware history facts
├── storage.rs  storage_health.rs  directory_usage.rs   storage and health facts;
│                                                       NVMe wear/spare warning rules
├── power.rs  npu.rs            power/RAPL and NPU accelerator facts
├── cpu_codename.rs  cpu_features.rs                    CPU identity facts
├── appearance.rs  percent.rs  text.rs  units.rs  tray.rs  presentation helpers
├── device_state.rs  system_health.rs  kernel_log.rs    system-level facts
├── session.rs  setup.rs  source.rs  target.rs          session identity, family availability and setup/source facts
└── identity.rs  hardware.rs  failure.rs                core identity and failure types
```

## Docs

- [`docs/MODULE_OWNERSHIP.md`](docs/MODULE_OWNERSHIP.md) — domain module ownership and pure function rules.
- [`docs/OBSERVATION_SEMANTICS.md`](docs/OBSERVATION_SEMANTICS.md) — observation value and state semantics.
- [`docs/WIRE_INGRESS.md`](docs/WIRE_INGRESS.md) — wire DTO ingress and immediate canonicalization.
