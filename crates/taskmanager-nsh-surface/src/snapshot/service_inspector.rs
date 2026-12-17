use super::cells::wrap;
use super::{Frame, FrameRow};
use crate::bridge::ServiceDetailsView;
use crate::ui::service_inspector::document_rows;

impl Frame {
    pub(super) fn service_inspector(
        &mut self,
        details: &ServiceDetailsView,
        offset: usize,
        with_controls: bool,
    ) {
        let columns = self.width;
        self.document_rows(
            document_rows(details, with_controls)
                .into_iter()
                .flat_map(move |row| {
                    let text = row.text();
                    wrap(&text, columns)
                        .map(|line| {
                            let text = line.trim_end().to_owned();
                            FrameRow {
                                service: Some(row.wrapped(text.clone())),
                                text,
                                target: None,
                                document: true,
                                chart: None,
                                system: None,
                                replay: None,
                                boot: None,
                                smart: None,
                                gpu_vram: None,
                                directory: None,
                            }
                        })
                        .collect::<Vec<_>>()
                }),
            offset,
        );
    }
}
