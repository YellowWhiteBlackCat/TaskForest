//! Storage pool topology presentation shared by frontends.

use taskforest_core::core::percent::precise_percent_text;
use taskforest_core::core::storage_pool::{
    StoragePoolKind, StoragePoolMemberStatus, StoragePoolTopology,
};
use taskmanager_application::i18n::t;

use super::missing_value;

/// Localized technology label for one storage pool family.
#[must_use]
pub fn storage_pool_kind_label(kind: StoragePoolKind) -> &'static str {
    t(match kind {
        StoragePoolKind::Raid => "storage_pool.kind_raid",
        StoragePoolKind::Lvm => "storage_pool.kind_lvm",
        StoragePoolKind::Zfs => "storage_pool.kind_zfs",
        StoragePoolKind::Btrfs => "storage_pool.kind_btrfs",
    })
}

/// Localized member-state label for one storage pool member.
#[must_use]
pub fn storage_pool_member_status_label(status: StoragePoolMemberStatus) -> &'static str {
    t(match status {
        StoragePoolMemberStatus::Online => "storage_pool.member_online",
        StoragePoolMemberStatus::Failed => "storage_pool.member_failed",
        StoragePoolMemberStatus::Spare => "storage_pool.member_spare",
        StoragePoolMemberStatus::Recovering => "storage_pool.member_recovering",
        StoragePoolMemberStatus::Missing => "storage_pool.member_missing",
        StoragePoolMemberStatus::Unknown => "storage_pool.member_unknown",
    })
}

fn rebuild_text(pool: &StoragePoolTopology) -> String {
    pool.rebuild_percent
        .filter(|value| value.is_finite() && (0.0..=100.0).contains(value))
        .map_or_else(|| missing_value().to_owned(), precise_percent_text)
}

fn degraded_text(pool: &StoragePoolTopology) -> String {
    pool.degraded.map_or_else(
        || missing_value().to_owned(),
        |degraded| t(if degraded { "common.yes" } else { "common.no" }).to_owned(),
    )
}

/// Compact topology summary naming the pool technology, level, member count,
/// rebuild percentage, and degraded verdict.
#[must_use]
pub fn storage_pool_summary(pool: &StoragePoolTopology) -> String {
    let kind = match pool.level.as_deref().filter(|value| !value.is_empty()) {
        Some(level) => format!("{} {level}", storage_pool_kind_label(pool.kind)),
        None => storage_pool_kind_label(pool.kind).to_owned(),
    };
    let mut parts = vec![kind];
    parts.push(format!(
        "{} {}",
        t("storage_pool.members"),
        pool.members.len()
    ));
    parts.push(format!(
        "{} {}",
        t("storage_pool.rebuild"),
        rebuild_text(pool)
    ));
    parts.push(format!(
        "{} {}",
        t("storage_pool.degraded"),
        degraded_text(pool)
    ));
    parts.join(" · ")
}

/// Structured rows for one storage pool detail group: kind/level, members
/// with per-member status, rebuild percentage, and degraded verdict.
#[must_use]
pub fn storage_pool_rows(pool: &StoragePoolTopology) -> Vec<(String, String)> {
    let kind = match pool.level.as_deref().filter(|value| !value.is_empty()) {
        Some(level) => format!("{} {level}", storage_pool_kind_label(pool.kind)),
        None => storage_pool_kind_label(pool.kind).to_owned(),
    };
    let members = if pool.members.is_empty() {
        missing_value().to_owned()
    } else {
        pool.members
            .iter()
            .map(|member| {
                format!(
                    "{} ({})",
                    member.device,
                    storage_pool_member_status_label(member.status)
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    vec![
        (t("storage_pool.kind").to_owned(), kind),
        (t("storage_pool.members").to_owned(), members),
        (t("storage_pool.rebuild").to_owned(), rebuild_text(pool)),
        (t("storage_pool.degraded").to_owned(), degraded_text(pool)),
    ]
}

#[cfg(test)]
#[path = "../../tests/headless/presentation/storage_pool_tests.rs"]
mod tests;
