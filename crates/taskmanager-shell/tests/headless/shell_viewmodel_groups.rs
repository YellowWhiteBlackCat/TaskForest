use super::{StatGroup, StatRow};

#[test]
fn a_live_row_and_a_spec_row_report_their_own_group() {
    let live = StatRow::text("common.utilization", Some("37.0%".to_owned()));
    let spec = StatRow::spec("cpu.base_speed", Some("3.80 GHz".to_owned()));
    assert_eq!(live.group(), StatGroup::Live);
    assert_eq!(spec.group(), StatGroup::Spec);
}

#[test]
fn a_pair_and_a_trend_row_are_live_readings() {
    let pair = StatRow::pair("mem.used", Some("12.6 GiB / 32.0 GiB".to_owned()));
    let trend = StatRow::trend(
        "proc.trend",
        "10.0%",
        "8.0%",
        "20.0%",
        "latest 10.0% · average 8.0% · peak 20.0%",
    );
    assert_eq!(pair.group(), StatGroup::Live);
    assert_eq!(trend.group(), StatGroup::Live);
}

#[test]
fn a_group_never_changes_the_row_label_or_value() {
    let live = StatRow::text("common.name", Some("CPU".to_owned()));
    let spec = StatRow::spec("common.name", Some("CPU".to_owned()));
    assert_eq!(live.label(), spec.label());
    assert_eq!(live.value(), spec.value());
    assert_ne!(live.group(), spec.group());
}

#[test]
fn an_uncollected_spec_row_keeps_the_renderer_dash() {
    // A `None` value means "applicable but uncollected": the row stays and
    // the renderer draws the shared dash. Grouping never changes that.
    let spec = StatRow::spec("cpu.base_speed", None);
    assert_eq!(spec.group(), StatGroup::Spec);
    assert_eq!(spec.value(), None);
}
