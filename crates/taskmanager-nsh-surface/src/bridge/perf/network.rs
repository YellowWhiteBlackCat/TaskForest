//! Network detail-page projection: adapter title, health/link vital line, and ordered stat rows mirroring GPUI `network_stats`.

use super::fact_icon::{fact_row, spec_row};
use super::*;

pub(crate) fn network_detail(
    n: &NetworkMetrics,
    units: UnitPreferences,
    listening: &[ListeningSocket],
) -> PerfDetailView {
    let is_wireless = n.adapter_type() == NetworkAdapterType::WiFi;
    let rate = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Network, true))
    };
    let qty = |value: Option<u64>| {
        value.map(|value| units.format_quantity(value, QuantityFamily::Network, false))
    };
    let mut stats = vec![
        fact_row(
            "device.status",
            t("device.status"),
            Some(t(device_status_i18n_key(n.device_state.status)).to_owned()),
        ),
        fact_row(
            "net.receive",
            t("net.receive"),
            rate(n.current_rx_bytes_per_sec()),
        ),
        fact_row(
            "net.send",
            t("net.send"),
            rate(n.current_tx_bytes_per_sec()),
        ),
        fact_row(
            "net.connection",
            t("net.connection"),
            n.current_link_up().map(|up| {
                t(if up {
                    "common.connected"
                } else {
                    "common.disconnected"
                })
                .to_owned()
            }),
        ),
        fact_row(
            "net.total_received",
            t("net.total_received"),
            qty(n.current_total_rx_bytes()),
        ),
        fact_row(
            "net.total_sent",
            t("net.total_sent"),
            qty(n.current_total_tx_bytes()),
        ),
        fact_row(
            "common.type",
            t("common.type"),
            Some(
                t(if is_wireless {
                    "sidebar.wireless"
                } else {
                    "net.wired"
                })
                .to_owned(),
            ),
        ),
    ];
    if let Some(ipv4) = n.ipv4_addr.as_deref() {
        stats.push(spec_row("net.ipv4", t("net.ipv4"), Some(ipv4.to_owned())));
    }
    if let Some(ipv6) = n.ipv6_addr.as_deref() {
        stats.push(spec_row("net.ipv6", t("net.ipv6"), Some(ipv6.to_owned())));
    }
    if let Some(mac) = n.mac_addr.as_deref() {
        stats.push(spec_row("net.mac", t("net.mac"), Some(mac.to_owned())));
    }
    if let Some(speed) = n.current_link_speed_mbps() {
        stats.push(fact_row(
            "net.link",
            t("net.link"),
            Some(format!("{speed} Mbps")),
        ));
        stats.push(fact_row(
            "common.utilization",
            t("common.utilization"),
            n.current_utilization_pct().map(percent_text),
        ));
    }
    if let Some(mtu) = n.current_mtu_bytes() {
        stats.push(spec_row("net.mtu", t("net.mtu"), Some(format!("{mtu} B"))));
    }
    if let Some(queue) = n.current_tx_queue_len() {
        stats.push(fact_row(
            "net.tx_queue",
            t("net.tx_queue"),
            Some(queue.to_string()),
        ));
    }
    let pair_row =
        |label_key: &'static str, rx: Option<u64>, tx: Option<u64>, stats: &mut Vec<StatRow>| {
            if rx.is_some() || tx.is_some() {
                let side = |value: Option<u64>| {
                    value.map_or_else(|| "—".to_owned(), |value| value.to_string())
                };
                stats.push(StatRow::text(
                    t(label_key),
                    Some(format!("{} / {}", side(rx), side(tx))),
                ));
            }
        };
    pair_row(
        "net.drops",
        n.current_rx_drops(),
        n.current_tx_drops(),
        &mut stats,
    );
    pair_row(
        "net.errors",
        n.current_rx_errors(),
        n.current_tx_errors(),
        &mut stats,
    );
    pair_row(
        "net.overruns",
        n.current_rx_overruns(),
        n.current_tx_overruns(),
        &mut stats,
    );
    if let Some(driver) = n.driver.as_deref() {
        stats.push(spec_row(
            "common.driver",
            t("common.driver"),
            Some(driver.to_owned()),
        ));
    }
    if let Some(adapter) = n.adapter.as_deref() {
        stats.push(spec_row(
            "common.adapter",
            t("common.adapter"),
            Some(adapter.to_owned()),
        ));
    }
    if let Some(master) = n
        .master_interface
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        stats.push(spec_row(
            "net.master",
            t("net.master"),
            Some(master.to_owned()),
        ));
    }
    if let Some(peer) = n
        .peer_interface
        .as_deref()
        .filter(|value| !value.is_empty())
    {
        stats.push(spec_row("net.peer", t("net.peer"), Some(peer.to_owned())));
    }
    if let Some(sig) = n.current_signal_dbm() {
        let quality = wifi_signal_quality_percent(sig);
        stats.push(fact_row(
            "common.signal",
            t("common.signal"),
            Some(format!("{sig} dBm ({})", percent_text(quality))),
        ));
    }
    if is_wireless {
        if let Some(bssid) = n.current_bssid() {
            stats.push(spec_row(
                "net.bssid",
                t("net.bssid"),
                Some(bssid.to_owned()),
            ));
        }
        let mut details = Vec::new();
        if let Some(protocol) = n.current_protocol() {
            details.push(format!("{} {protocol}", t("net.protocol")));
        }
        if let Some(channel) = n.current_channel() {
            details.push(format!("{} {channel}", t("net.channel")));
        }
        if let Some(width) = n.current_channel_width_mhz() {
            details.push(format!("{} {width} MHz", t("net.channel_width")));
        }
        if let Some(frequency) = n.current_frequency_mhz() {
            details.push(format!("{} {frequency} MHz", t("net.frequency")));
        }
        if let Some(rate) = n.current_rx_bitrate_mbps() {
            details.push(format!("{} {rate} Mbps", t("net.rx_rate")));
        }
        if let Some(rate) = n.current_tx_bitrate_mbps() {
            details.push(format!("{} {rate} Mbps", t("net.tx_rate")));
        }
        if !details.is_empty() {
            stats.push(fact_row(
                "net.wireless_details",
                t("net.wireless_details"),
                Some(details.join(" · ")),
            ));
        }
    }
    if !listening.is_empty() {
        stats.push(fact_row(
            "net.listening_ports",
            t("net.listening_ports"),
            Some(listening.len().to_string()),
        ));
        let mut sorted: Vec<&ListeningSocket> = listening.iter().collect();
        sorted.sort_by_key(|socket| {
            (
                socket.transport.to_string(),
                socket.local.as_socket_addr().map_or(0, |addr| addr.port()),
                socket.pid,
            )
        });
        for socket in &sorted {
            let owner = match socket.pid {
                Some(pid) => match socket.process_name.as_deref() {
                    Some(name) if !name.is_empty() => format!("{pid} {name}"),
                    _ => format!("{pid} {}", missing_value()),
                },
                None => missing_value().to_owned(),
            };
            let value = if listening_port_conflicts(&sorted, socket) {
                format!("{owner} · {}", t("net.port_conflict"))
            } else {
                owner
            };
            stats.push(StatRow::text(
                format!("{} {}", socket.transport, socket.local),
                Some(value),
            ));
        }
    }
    let vital_segments = {
        let mut segments = vec![t(device_status_i18n_key(n.device_state.status)).to_owned()];
        if let Some(speed) = n.current_link_speed_mbps() {
            segments.push(format!("{speed} Mbps"));
        }
        segments.join(" · ")
    };
    detail(
        &format!("network:{}", n.device_id),
        network_title(n, is_wireless),
        n.ipv4_addr.as_deref().unwrap_or_default().to_owned(),
        Some(vital_segments),
        stats,
        status_footer(n.device_state.status),
    )
}

fn network_category_key(adapter: NetworkAdapterType) -> &'static str {
    match adapter {
        NetworkAdapterType::Ethernet => "settings.network_wired",
        NetworkAdapterType::WiFi => "settings.network_wireless",
        NetworkAdapterType::Vpn => "settings.network_vpn",
        NetworkAdapterType::Virtual => "settings.network_virtual",
        NetworkAdapterType::Unknown | NetworkAdapterType::Loopback | NetworkAdapterType::Other => {
            "settings.network_other"
        }
    }
}

fn network_title(network: &NetworkMetrics, is_wireless: bool) -> String {
    match (is_wireless, network.current_ssid()) {
        (true, Some(ssid)) if !ssid.is_empty() => format!(
            "{}: {} ({})",
            t("sidebar.wifi"),
            ssid,
            network.interface_name
        ),
        (true, _) => format!("{} ({})", t("sidebar.wireless"), network.interface_name),
        (false, _) => format!(
            "{} ({})",
            t(network_category_key(network.adapter_type())),
            network.interface_name
        ),
    }
}

/// Link-speed ceiling for the network graph when dynamic scaling is off
/// (GPUI `network_link_speed_graph_max`).
pub(crate) fn network_link_speed_graph_max(network: &NetworkMetrics) -> Option<f32> {
    let speed_mbps = network.current_link_speed_mbps()?;
    let speed_mbps = u32::try_from(speed_mbps.min(u64::from(u32::MAX))).ok()?;
    let speed_mbps = u16::try_from(speed_mbps).ok()?;
    Some((f32::from(speed_mbps) / 8.0).max(1.0))
}

/// A listening socket conflicts when another socket bound to the
/// same transport and local port carries a different owning pid —
/// the classic "second daemon grabbed my port" ownership dispute.
fn listening_port_conflicts(sorted: &[&ListeningSocket], socket: &ListeningSocket) -> bool {
    let Some(port) = socket.local.as_socket_addr().map(|addr| addr.port()) else {
        return false;
    };
    let Some(pid) = socket.pid else {
        return false;
    };
    sorted.iter().any(|other| {
        other.transport == socket.transport
            && other.pid.is_some_and(|other_pid| other_pid != pid)
            && other
                .local
                .as_socket_addr()
                .is_some_and(|addr| addr.port() == port)
    })
}
