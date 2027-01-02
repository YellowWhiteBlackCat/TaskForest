# ADR-067: Local read-only MCP server and web dashboard trust boundary

Status: proposed (pre-implementation contract; no MCP server or web dashboard
code exists yet)

## Context

The 0.9.0 parity plan adds two local read-only observation surfaces outside the
NSH and TUI product processes: `OPS-0910` (local MCP server, default off,
stdio-first with optional loopback and token) and `OPS-0917` (local read-only
web dashboard, default off, loopback only, explicit opt-in, independent ADR).
Both expose the same observation projections that NSH and TUI consume (snapshot,
processes, history, services/startups read views, diagnostics/health, and rule
state), and both must reuse `DIAG-0809` redaction.

TaskForest is unprivileged by default (ADR-023) and frontends never read OS
sources directly. ADR-055 defines the trust boundary for TaskForest-to-TaskForest
IPC; an MCP client or web browser is an external local client and therefore
needs its own explicit boundary. Loopback binding alone is not authentication:
other local users and browser-origin attacks (DNS rebinding, CSRF, permissive
CORS) still apply. An MCP client is also untrusted input; prompt injection or a
misbehaving client must not turn read access into write or control access.

## Decision

1. **Two opt-in features, both default off.** `OPS-0910` and `OPS-0917` are
   disabled in fresh and migrated configurations and are never enabled by
   packaging, updates, or first-run defaults. Enabling either requires an
   explicit user consent step and records the chosen transport/mode; the
   running state is observable and can be stopped immediately.
2. **MCP transport and tools.** The MCP server prefers stdio; optional network
   access is loopback only and requires a per-session bearer token. The tool
   whitelist is explicit and versioned: snapshot, process list/detail, history
   query, read-only service/startup listing, diagnostics/health, and rule
   status. Write, control, remote-host, raw-shell, file-write, and credential
   tools do not exist in the registry (absent, not merely hidden or disabled at
   the transport).
3. **Web dashboard surface.** The dashboard serves read-only snapshot, history,
   and health pages from the shared observation projection; it has no write,
   control, or shell endpoint. It binds only to a loopback address on an
   explicitly chosen port, serves embedded/audited static assets, and carries a
   per-session authentication token plus Host header allowlisting, Origin
   checks, same-site cookie/CSRF defenses, and a deny-by-default CORS policy.
   Heavy frontend or server dependencies require `DEP-0902` audit before use.
4. **Shared read-only projection and redaction.** Both surfaces serialize only
   application-owned read projections after `DIAG-0809` redaction. Sensitive
   process environment, command lines, user paths, and credentials are redacted
   by default; the same data policy applies to both transports, and an
   unavailable/denied value stays typed rather than becoming zero or empty.
5. **Bounded requests and audit.** Every tool/endpoint has schema validation,
   bounded concurrency, request timeout, response size limit, and cancellation;
   work never blocks collection or UI threads. Each call/request records an
   audit event with time, tool/route, argument digest, result size, and outcome.
   Audit records never store sensitive values or tokens.
6. **Typed failures and fail-closed disable.** Disabled, unauthorized, denied,
   invalid-schema, timeout, over-limit, and transport errors are distinct typed
   outcomes. Disabling stops listeners and invalidates the session token;
   authentication/authorization failures never fall back to an unauthenticated
   loopback server.

## Threat model / trust boundary

- **Assets:** live and historical telemetry, process metadata and sensitive
  fields, service/startup inventory, diagnostics, auth token, and host
  resources (CPU/memory/file descriptors).
- **Adversaries:** a malicious website or browser page (DNS rebinding, CSRF,
  cross-origin reads), another local unprivileged user, an untrusted MCP client
  or model-driven caller, and a local process probing loopback ports. Remote
  network peers are outside the boundary because no non-loopback bind is
  permitted.
- **Boundary:** external clients are untrusted. The servers run with the same
  unprivileged identity as the application and hold no escalation capability.
  Redaction happens before serialization; the capability exposed is read-only.
  Loopback is not a trust signal, so Host/Origin/CSRF and token checks are
  enforced even on loopback. Stdio inherits the parent process trust but is
  still restricted to the read-only whitelist, redaction, and audit.

## Required safeguards

- Default off; explicit opt-in per surface; no silent enablement or auto-start.
- Loopback-only bind validation for any network transport; no wildcard,
  external interface, or reverse-proxy/TLS mode.
- High-entropy per-session token stored with user-only permissions, never
  logged or returned in audit; token rotation/invalidations on disable.
- Host header allowlist, Origin validation, CSRF/same-site defenses, and
  deny-by-default CORS for the dashboard; no authenticated cross-origin access.
- Enumerated read-only tool/route allowlist with no write/control/shell
  handlers present in code; versioned schemas and bounded inputs/outputs.
- Shared redaction with fail-closed behavior and zero sensitive-value leakage
  fixtures; typed unavailable/denied results, never fabricated zeros.
- Per-request timeout, concurrency cap, output-size cap, and cancellation;
  collection/UI threads are never blocked.
- Audit of time, caller class, tool/route, argument digest, result size, and
  outcome without sensitive values.
- Immediate stop path that closes listeners and drops tokens; typed errors for
  disabled, unauthorized, invalid, timed-out, and over-limit requests.

## Explicit non-goals

- Remote access, public internet exposure, TLS termination, reverse proxies,
  or multi-user accounts/RBAC.
- Any write, process control, service/startup mutation, file modification,
  remote shell, or arbitrary command tool/endpoint.
- Exposing raw environment variables, credentials, or unredacted command lines.
- Replacing NSH or TUI, running a permanently installed background service, or
  treating the MCP client as a trusted local operator.
- Browser automation, external CDN assets, or unaudited heavy web frameworks.

## Consequences and rollback

This ADR is a contract only; no server implementation exists yet. Future work
must implement each surface as an optional adapter over the shared read-only
projection without changing core facts or the NSH/TUI data path. Because both
surfaces are default off, rollback is simply leaving them disabled or removing
the adapter/config key; disabling closes listeners, invalidates tokens, and
leaves telemetry collection unchanged. Accepting this ADR does not claim
parity delivery; the tasks remain open until their verification evidence lands.

## Verification obligations

- Tests/guards prove default-off behavior, explicit opt-in, loopback-only bind,
  and rejection of wildcard/non-loopback addresses.
- Authentication tests reject missing/wrong tokens; Host/Origin/CSRF/CORS tests
  cover DNS-rebinding and cross-origin attempts.
- Allowlist census tests prove no write/control/shell tool or endpoint exists;
  schema/versioning tests cover protocol and invalid-input handling.
- Redaction fixtures prove zero sensitive-field leakage on both surfaces;
  bounded concurrency/timeout/cancel tests prove no collection or UI blocking.
- Audit tests verify shape and absence of sensitive values; dependency audit is
  recorded under `DEP-0902` before adding libraries.
- Real MCP-client and browser receipts are collected only after implementation
  and recorded per repository evidence rules; none are fabricated or claimed
  by this ADR.
