//! Terminal-only host actions for the shared System projection.

use super::Controls;

impl Controls {
    pub(super) fn copy_system_body(&self) {
        let mut body = None;
        self.apply(|session| body = session.copyable_system_body());
        let Some(body) = body else { return };
        let controls = self.clone();
        self.task(async move {
            let _ = crate::clipboard::request(body).await;
            controls.apply(|_| {});
        });
    }
}
