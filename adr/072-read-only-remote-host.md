# ADR-072: Read-only remote host observation trust boundary

Status: proposed (pre-implementation contract; no remote transport or multi-host
inventory implementation exists yet)

## Context

The 0.9.0 long-running window adds `OPS-0906` (read-only remote host
observation over SSH) and `OPS-0907` (multi-host inventory). The product must
observe other machines without becoming a remote shell, an implicit privilege
escalation channel, or a credential broker. `ADR-067` covers local read-only
observation servers (MCP and web dashboard); remote hosts are a distinct
trust boundary because data crosses a network and a remote process identity.

## Decision

1. **Read-only remote observation only.** Remote hosts are polled through a
   fixed, versioned command allowlist that returns TaskForest observation
   snapshots/history. There is no remote shell, file write, process control,
   service control, port forwarding, SFTP upload, or arbitrary command
   execution. Unknown commands are rejected by the allowlist before any
   transport call.
2. **Default off and explicit opt-in per host.** No remote host is configured
   or contacted by default. Adding a host requires explicit user consent,
   records the chosen endpoint/identity, and can be removed or disabled at any
   time. Credentials are referenced by opaque handle, never logged or included
   in projections, audit entries, or exports.
3. **Host key verification and identity separation.** SSH host keys are
   verified against a recorded fingerprint; a changed or unknown key fails
   closed with a typed outcome (`HostKeyMismatch`/`HostKeyUnknown`) and never
   falls back to trust-on-first-use silently. Remote host identity is a typed
   `RemoteHostId` separate from local identity; remote PIDs, devices, process
   keys, and history are never merged with local ones.
4. **Bounded requests and honest staleness.** Every remote request has a
   schema version check, timeout, concurrency bound, and response size cap.
   Offline, stale, version-incompatible, authentication-failed, and
   timeout outcomes are distinct typed states. Missing observations stay
   missing; a failed remote source never fabricates zero, an empty list, or a
   successful snapshot.
5. **Transport isolation and audit.** The transport adapter is injected behind
   a port owned by the platform/application boundary. Remote reads are
   audited with host id, command token, timestamp, outcome, and result size;
   credentials and raw payloads are excluded. Network work never blocks
   collection or UI threads.
6. **No implicit escalation.** The local application runs unprivileged and
   never forwards local privileges to a remote host. Remote command allowlist
   entries are fixed observation requests; there is no parameter that can
   turn an observation request into an arbitrary command.

## Threat model / trust boundary

- **Assets:** local credentials/keys, remote host integrity, observed remote
  telemetry and metadata, local process resources, and user privacy.
- **Adversaries:** a malicious or compromised remote host, a man-in-the-middle
  on the network, a changed host key, a hostile response payload, and a local
  caller attempting to smuggle commands through parameters.
- **Boundary:** the remote peer is untrusted input. Responses are bounded,
  parsed into typed observation models, and validated; they never execute
  code or control the local machine. The local application never opens a
  remote shell or write path.

## Required safeguards

- Default off; explicit per-host opt-in; removal stops all polling.
- Host key fingerprint verification; changed/unknown key fails closed.
- Fixed read-only command allowlist with bounded arguments and response size.
- Schema version negotiation with typed incompatibility; timeouts and
  concurrency caps; no unbounded retry storm.
- Credential handles never serialized to projections, audit, or exports.
- Audit entries bounded and free of sensitive values.
- All failures (auth, timeout, host key, offline, version mismatch) are typed
  and visible; no silent fallback to local data or fabricated zeros.

## Consequences

- `OPS-0906` and `OPS-0907` share this contract; `OPS-0908` CLI JSON carries the
  typed multi-host results and `REL-1006` reviews the transport and credential
  handling.
- Remote observation is a separate product surface from local monitoring; it
  cannot be used to control remote processes or services.
