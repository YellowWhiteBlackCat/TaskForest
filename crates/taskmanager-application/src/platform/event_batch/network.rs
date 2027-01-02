//! Correlated socket-inventory events appended to the bounded
//! `PlatformEventBatch`.

use super::super::{SocketControlEvent, SocketInventoryEvent};
use super::{CorrelatedEvent, PlatformEventBatch, PlatformEventContext};

pub type CorrelatedSocketInventoryEvent = CorrelatedEvent<SocketInventoryEvent>;

pub(super) fn push_socket_inventory(
    batch: &mut PlatformEventBatch,
    context: PlatformEventContext,
    event: SocketInventoryEvent,
) {
    batch
        .socket_inventory_events
        .push(CorrelatedEvent::new(context, event));
}

pub type CorrelatedSocketControlEvent = CorrelatedEvent<SocketControlEvent>;

pub(super) fn push_socket_control(
    batch: &mut PlatformEventBatch,
    context: PlatformEventContext,
    event: SocketControlEvent,
) {
    batch
        .socket_control_events
        .push(CorrelatedEvent::new(context, event));
}
