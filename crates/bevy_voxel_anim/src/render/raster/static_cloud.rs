//! Ultra consumes static pages directly without scratch centres.
use super::{Inputs, Issue, Subject, groups::Source, layout::Pages};
use crate::render::static_cloud::{Cloud, Clouds};
use bevy::{
    prelude::*,
    render::{RenderApp, storage::ShaderBuffer},
};

impl Inputs<'_, '_> {
    pub(super) fn static_subject(&self, cloud: &Cloud) -> Result<Subject<'_>, Issue> {
        if !cloud.points.opaque() {
            return Err(Issue::Subject);
        }
        self.static_uploads
            .as_ref()
            .and_then(|u| u.ready_page(&cloud.points, &self.pages))
            .ok_or(Issue::Pending)?;
        let points = &self
            .pages
            .get(cloud.points.id())
            .ok_or(Issue::Pending)?
            .buffer;
        Ok(Subject {
            source: Source {
                id: cloud.layout,
                pages: Pages {
                    points,
                    poses: None,
                },
            },
            row: cloud.row,
            count: u32::try_from(cloud.points.point_count()).map_err(|_| Issue::Extent)?,
        })
    }
}

/// Audit this isolated example's main and render worlds after readback or teardown.
pub fn verified(app: &App, active: bool) -> bool {
    use super::pipelines::Slot;
    let render = app.sub_app(RenderApp).world();
    let views = render.resource::<super::Views>();
    let expected = usize::from(active);
    if render.resource::<Clouds>().0.len() != expected
        || views.states.len() != expected
        || app.world().resource::<Assets<ShaderBuffer>>().len() != expected
    {
        return false;
    }
    views.states.values().all(|layers| {
        let [pass] = layers.passes.as_slice() else {
            return false;
        };
        let unused = |slot| matches!(slot, Slot::Poses | Slot::Jobs | Slot::Centres);
        pass.reservation.inputs.poses.is_none()
            && pass.reservation.layout.jobs == 0
            && !pass.buffers.keys().any(|&slot| unused(slot))
            && pass
                .ready
                .stages
                .iter()
                .all(|(_, bindings, _)| !bindings.iter().any(|&(_, slot, _)| unused(slot)))
    })
}
