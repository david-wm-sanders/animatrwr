//! Position control help after the toolbar and translated captions have been laid out.
use super::{ToolPanel, popup::Popup};
use crate::plugins::viewer::ui::hud::{FrameStats, Status};
use bevy::{prelude::*, ui::UiGlobalTransform};
use std::iter::once;

const GAP: f32 = 12.;

#[derive(Component, Clone, Copy, Default)]
pub(super) enum TooltipPlacement {
    #[default]
    LeftOfPanel,
    LeftOfRow,
    AboveButton,
    AboveRight,
}

impl TooltipPlacement {
    /// Start nearer the panel, then ease out to the normal gap.
    pub(super) fn entrance_offset(self) -> Vec2 {
        match self {
            Self::LeftOfPanel | Self::LeftOfRow => Vec2::new(6., 0.),
            Self::AboveButton | Self::AboveRight => Vec2::new(0., 6.),
        }
    }

    fn centre(self, panel: Rect, button: Vec2, half: Vec2) -> Vec2 {
        let left = panel.min.x - GAP - half.x;
        let above = panel.min.y - GAP - half.y;
        match self {
            Self::LeftOfPanel => Vec2::new(left, panel.center().y),
            Self::LeftOfRow => Vec2::new(left, button.y),
            Self::AboveButton => Vec2::new(button.x, above),
            Self::AboveRight => Vec2::new(panel.max.x - half.x, above),
        }
    }
}

type Obstacle = Or<(With<TooltipPlacement>, With<Status>, With<FrameStats>)>;

pub(super) fn position_help(
    popup: Single<(Entity, &Popup, &Visibility, &ChildOf, &ComputedNode)>,
    viewport: Single<&ComputedNode, With<ToolPanel>>,
    children: Query<&Children>,
    panels: Query<(Entity, Option<&TooltipPlacement>, &Visibility), Obstacle>,
    mut nodes: Query<(&ComputedNode, &mut UiGlobalTransform)>,
    mut obstacles: Local<Vec<Rect>>,
) {
    let (entity, anchor, visibility, root, node) = *popup;
    let Popup::Help { target, group, .. } = *anchor else {
        return;
    };
    if *visibility == Visibility::Hidden || viewport.is_empty() || node.is_empty() {
        return;
    }

    // Work in logical pixels throughout, including at high DPI and custom UI scales.
    let scale = node.inverse_scale_factor();
    let bounds = |id| {
        let (node, transform) = nodes.get(id).ok()?;
        (!node.is_empty())
            .then(|| Rect::from_center_size(transform.translation * scale, node.size() * scale))
    };
    let Ok((_, Some(placement), _)) = panels.get(group) else {
        return;
    };
    let (Some(panel), Some(button)) = (bounds(group), bounds(target)) else {
        return;
    };
    let size = node.size() * scale;
    let preferred = placement.centre(panel, button.center(), size * 0.5);
    obstacles.clear();
    obstacles.extend(
        panels
            .iter()
            .filter(|(_, _, visibility)| **visibility != Visibility::Hidden)
            .filter_map(|(id, _, _)| bounds(id)),
    );
    let centre = fit(preferred, size, viewport.size() * scale, &obstacles);

    // Bevy has already propagated transforms. Shift the whole tooltip this frame
    // relative to its fixed root, leaving the panel's local pop-in motion intact.
    let Ok((_, origin)) = nodes.get(root.parent()) else {
        return;
    };
    let shift = UiGlobalTransform::from_translation((centre / scale - origin.translation).round());
    for id in once(entity).chain(children.iter_descendants(entity)) {
        if let Ok((_, mut transform)) = nodes.get_mut(id) {
            *transform = shift * *transform;
        }
    }
}

fn fit(preferred: Vec2, size: Vec2, viewport: Vec2, panels: &[Rect]) -> Vec2 {
    let half = size * 0.5;
    let inset = (half + GAP).min(viewport * 0.5);
    let clamp = |point: Vec2| point.clamp(inset, (viewport - inset).max(inset));
    let preferred = clamp(preferred);
    let overlap = |centre| {
        let rect = Rect::from_center_size(centre, size);
        panels
            .iter()
            .map(|p| rect.intersect(p.inflate(GAP)).area())
            .sum::<f32>()
    };
    let mut best = preferred;
    let mut score = (overlap(best), 0.);
    if score.0 == 0. {
        return best;
    }

    // The closest clear position can sit against two different panels, e.g.
    // above the dock and left of the rail. Minimise overlap if no gap fits.
    let xs = once(preferred.x).chain(
        panels
            .iter()
            .flat_map(|p| [p.min.x - GAP - half.x, p.max.x + GAP + half.x]),
    );
    let ys = once(preferred.y).chain(
        panels
            .iter()
            .flat_map(|p| [p.min.y - GAP - half.y, p.max.y + GAP + half.y]),
    );
    for x in xs {
        for y in ys.clone() {
            let point = clamp(Vec2::new(x, y));
            let candidate = (overlap(point), point.distance_squared(preferred));
            if candidate < score {
                best = point;
                score = candidate;
            }
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_layout_clears_the_hud_rail_and_dock() {
        let screen = Vec2::new(800., 600.);
        let hud = Rect::new(12., 12., 500., 112.);
        let top = Rect::new(536., 12., 788., 82.);
        let rail = Rect::new(598., 104., 788., 490.);
        let dock = Rect::new(14., 526., 546., 568.);
        let corner = Rect::new(598., 498., 788., 568.);
        let panels = [hud, top, rail, dock, corner];
        let size = Vec2::new(368., 88.);
        for (placement, panel, button) in [
            (TooltipPlacement::LeftOfPanel, top, top.center()),
            (TooltipPlacement::LeftOfRow, rail, Vec2::new(660., 160.)),
            (TooltipPlacement::AboveButton, dock, Vec2::new(520., 547.)),
            (TooltipPlacement::AboveRight, corner, corner.center()),
        ] {
            let preferred = placement.centre(panel, button, size * 0.5);
            let tooltip = Rect::from_center_size(fit(preferred, size, screen, &panels), size);
            assert!(tooltip.min.cmpge(Vec2::splat(GAP)).all());
            assert!(tooltip.max.cmple(screen - GAP).all());
            for obstacle in panels {
                assert!(
                    tooltip.intersect(obstacle.inflate(GAP)).is_empty(),
                    "{tooltip:?} on {obstacle:?}"
                );
            }
        }
    }

    #[test]
    fn clamp_handles_wrapped_dock_edges_and_tiny_windows() {
        let screen = Vec2::new(800., 600.);
        let size = Vec2::new(240., 60.);
        let dock = Rect::new(12., 452., 548., 568.);
        let preferred =
            TooltipPlacement::AboveButton.centre(dock, Vec2::new(48., 540.), size * 0.5);
        assert_eq!(fit(preferred, size, screen, &[dock]), Vec2::new(132., 410.));
        let tiny = Vec2::new(160., 50.);
        assert_eq!(fit(preferred, size, tiny, &[]), tiny * 0.5);
    }
}
