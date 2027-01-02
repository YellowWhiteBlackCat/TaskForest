# ADR-068: Windows optional hardware sensor backend deferred pending signed-helper evidence

Status: deferred (no signed helper, approved license, or real hardware receipt
exists; Windows CPU temperature/power/fan remain typed `Unsupported`)

## Context

`PLAT-0902` asks whether TaskForest should add an optional Windows hardware
sensor backend for CPU temperature, power, and fan readings, comparable to
tools that use PawnIO or another signed driver/helper. TaskForest currently
reports these readings as typed `Unsupported` on Windows and must never
fabricate a value.

Such a backend would be a new high-privilege trust root: a kernel driver or
privileged helper that reads hardware registers or firmware interfaces. The
repository's safe-Rust boundaries are limited to the four audited unsafe trust
roots of ADR-022/024/025/031 and ADR-056's single lint source; ADR-031 covers
Windows native APIs but not a sensor driver, and ADR-035 defines UAC transport
rather than driver installation. There is today no approved PawnIO or helper
dependency, no license/supply-chain review, no install/uninstall design, no
signed-binary verification path, and no real-hardware receipt in the repository.
Competitor feature parity does not by itself justify expanding the kernel/helper
attack surface.

## Decision

1. **Defer the capability and keep honest absence.** Do not add PawnIO, any
   kernel driver, MSR-access driver, privileged sensor helper, WMI/PowerShell
   background service, or new unsafe/native boundary for 0.9.0. Windows CPU
   temperature, power, and fan readings remain typed `Unsupported` (or
   `PermissionDenied` where a future probe reports a denied capability), never
   zero or a copied placeholder.
2. **Reconsider only when every hard condition is met.** A future change must:
   - land a dedicated ADR/threat-model amendment that names the exact signed
     helper/driver boundary, signing and provenance verification, license
     review, and supply-chain owner;
   - define an optional component installer with explicit user consent,
     default-off behavior, verifiable install, clean uninstall, and rollback to
     typed `Unsupported`;
   - confine the component to read-only sensors with a fixed request/response
     allowlist, bounded parser, and no arbitrary register/IO/MMIO access from
     the application;
   - prove absent-driver, missing-permission, helper-unavailable, and uninstall
     rollback behavior with fixtures/tests;
   - provide a real-hardware receipt on an actual Windows target, recorded as
     private/manual evidence rather than a public host snapshot or fabricated
     claim; and
   - pass the `REL-1006` security review and `DEP-0902` dependency audit.
3. **No silent installation or escalation.** The application stays
   unprivileged; any future helper is a separate minimal signed component
   installed only by explicit opt-in. No MSR writes, overclocking, fan control,
   PowerShell/WMI polling service, or provider setup happens automatically.
   If any hard condition cannot be satisfied, the decision remains an
   evidence-backed deferral/rejection rather than a partial unsupported claim.

## Threat model / trust boundary

- **Assets:** Windows kernel and OS security, device stability, user privacy,
  signed-binary trust, and TaskForest's unprivileged process model.
- **Adversaries and failure modes:** a tampered or malicious driver/helper,
  unvalidated firmware/EC access, parser overrun or hang, privileged install
  abuse, persistent driver residue after uninstall, license/supply-chain
  contamination, and an application path that accidentally exposes arbitrary
  register or IO access.
- **Boundary:** the desktop application never receives raw kernel/device
  access. If the capability is ever implemented, only a separate signed helper
  may perform a fixed read-only sensor operation and return typed values over a
  bounded IPC contract. The application and its UI remain unprivileged, and no
  write/control path exists.

## Required safeguards

These safeguards are obligations for any future implementation and are absent
today by design:

- Optional install, default off, explicit consent, clean uninstall; no silent
  driver/helper installation and no background service.
- Dedicated signed helper/driver boundary with provenance/provenance check,
  reviewed license, reproducible/signature verification, and rollback plan.
- Read-only fixed sensor allowlist; no MSR writes, no overclock, no fan/voltage/
  power-limit control, no arbitrary device IOCTL/register passthrough.
- Bounded parser with length/rate/time limits and fail-closed handling.
- Distinct typed `Unsupported`, `PermissionDenied`, `HelperUnavailable`, and
  parse/protocol failures; no fabricated values or zero substitution.
- No PowerShell/WMI background service; no silent privilege escalation; all
  privileged actions gated by the OS-native per-feature model of ADR-023/035.
- Audit/observability of install/remove state and failures without sensitive
  host data; uninstaller restores pre-install state and removes residues.

## Explicit non-goals

- CPU/GPU control, overclocking, undervolting, voltage or fan control, or any
  hardware write path.
- Installing a driver automatically, silently, or as a required dependency of
  the base application.
- A permanent Windows service, WMI/PowerShell polling daemon, or background
  helper that runs without user opt-in.
- Claiming sensor availability on hardware or Windows builds where the helper
  is absent or denied, or presenting placeholder temperatures/power as facts.
- Changing the four audited unsafe trust roots of ADR-056 without a separate
  ADR amendment.

## Consequences and rollback

No dependency, helper, driver, or capability is added by this ADR. Windows
users retain the honest typed gap; the shared sensor contracts remain
reusable if conditions are met later. Any future implementation must be
removable: disabling or uninstalling the optional component stops the helper,
removes its files/service registration, and returns the capability to typed
`Unsupported` without affecting other telemetry. Superseding this deferral
requires a new or amended ADR that records the hard-condition evidence; until
then, this ADR is the current decision.

## Verification obligations

- Architecture/dependency guards prove no PawnIO, kernel driver, privileged
  sensor helper, WMI/PowerShell background service, or new unsafe trust root is
  introduced by the deferral.
- Capability tests prove Windows CPU temperature/power/fan remain typed
  `Unsupported` and are never reported as zero or stale values.
- If a future proposal is made, it must supply fixture/parser bounds tests,
  missing-driver and permission-denied tests, install/uninstall rollback tests,
  signed-helper verification evidence, license/dependency audit, and a separate
  real-hardware receipt; those receipts do not exist yet.
- Manual hardware evidence stays private and is not replaced by fixture or
  synthetic claims.
