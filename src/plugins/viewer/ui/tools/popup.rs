//! One non-interactive overlay for notifications, picker errors and control help.
use super::*;
use crate::plugins::viewer::{
    camera::{ViewerCamera, raster_issue},
    i18n::Hud,
    input::Frame,
    photo::{Failure, Notice},
    settings::{Feedback, autosave::SaveFailure},
    ui::search::switch_failure,
};
use bevy::{
    feathers::constants::fonts,
    text::{FontSourceTemplate, LineBreak},
};
use bevy_voxel_anim::{
    VoxelPath, VoxelRasterCamera, VoxelRasterIssue, VoxelRenderIssue, VoxelRenderStatus,
};
use icons::Icon;
use placement::TooltipPlacement;

const SWITCH_ERROR: f32 = 5.;
const WARNING: Color = Color::srgb_u8(255, 188, 100);
const POP: f32 = 0.12;
const FADE: f32 = 0.25;

pub(super) fn fade_alpha(elapsed: f32, duration: f32) -> f32 {
    ((duration + FADE - elapsed) / FADE).clamp(0., 1.)
}

#[derive(Component, Clone, Copy, Default, PartialEq)]
pub(super) enum Popup {
    #[default]
    Notice,
    Help {
        target: Entity,
        group: Entity,
        entrance: Vec2,
    },
}

#[derive(Component, Clone, Default)]
struct Glyph;

#[derive(Component, Clone, Default)]
struct Caption;

fn caption(size: f32) -> impl Scene {
    bsn! {
        Caption
        Text("")
        TextFont {font:FontSourceTemplate::Handle(fonts::REGULAR),font_size:FontSize::Px(size)}
        TextLayout::linebreak(LineBreak::WordOrCharacter)
        Pickable::IGNORE
    }
}

pub(super) fn setup(mut commands: Commands) {
    // The picker hides the toolbar. Keep feedback in its own root above both.
    commands.spawn_scene(bsn! {
        GlobalZIndex(102)
        Node {
            position_type:PositionType::Absolute, top:percent(20),
            width:percent(100), height:px(0),
            justify_content:JustifyContent::Center, align_items:AlignItems::Center,
        }
        Pickable::IGNORE
        Children [
            Popup::Notice
            Visibility::Hidden
            @panel()
            Node {
                flex_direction:FlexDirection::Row, column_gap:px(10),
                padding:UiRect::axes(px(12),px(7)), max_width:Val::Vw(48.),
                border_radius:BorderRadius::all(px(8)),
            }
            Children [
                Glyph
                ImageNode
                Node { width:px(32),height:px(32),flex_shrink:0. }
                Pickable::IGNORE
                --
                Node {flex_direction:FlexDirection::Column, row_gap:px(1),max_width:px(440),min_width:px(0)}
                Pickable::IGNORE
                Children [
                    @caption(15.)
                    Description
                    --
                    @caption(13.)
                    Detail
                ]
                --
                @caption(13.)
                TextLayout::no_wrap()
                Node {flex_shrink:0.,padding:UiRect::axes(px(6),px(2)),border_radius:BorderRadius::all(px(4))}
                BackgroundColor(Color::NONE)
            ]
        ]
    });
}

#[derive(Default)]
pub(super) struct State {
    target: Option<Entity>,
    hovered: Option<Entity>,
    prefer_hover: bool,
    elapsed: f32,
    showing: bool,
    action_notice: Option<Icon>,
}

#[derive(Message)]
pub(super) struct SettingsSaved;

// A save may fail while a modal is hiding the toolbar. Keep the warning
// until the viewer can actually display it.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct SaveNotices<'w, 's> {
    saved: MessageReader<'w, 's, SettingsSaved>,
    failures: MessageReader<'w, 's, SaveFailure>,
    warning: Local<'s, Option<(SaveFailure, f32)>>,
}

impl SaveNotices<'_, '_> {
    fn action(&mut self, rotation: &Res<bevy_voxel_anim::RotationSettings>) -> Option<Icon> {
        if self.saved.read().count() > 0 {
            Some(Icon::Settings)
        } else {
            (rotation.is_changed() && !rotation.is_added()).then_some(Icon::Rotation)
        }
    }

    fn receive(&mut self) {
        if let Some(&failure) = self.failures.read().last() {
            *self.warning = Some((failure, 0.));
        }
    }

    fn show_warning(&mut self, dt: f32, c: &Controls, view: &mut View, blocked: bool) -> bool {
        let Some((failure, elapsed)) = &mut *self.warning else {
            return false;
        };
        if blocked {
            return false;
        }
        *elapsed += dt;
        if *elapsed >= SWITCH_ERROR + FADE {
            *self.warning = None;
            return false;
        }
        let detail = match failure {
            SaveFailure::Blocked => c.msg_settings_blocked(),
            SaveFailure::Changed => c.msg_settings_autosave_changed(),
            SaveFailure::Write => c.msg_settings_autosave_failed(),
        };
        view.set(Content::notice(
            Icon::Settings,
            c.msg_settings_title(),
            detail,
        ));
        view.animate(*elapsed, SWITCH_ERROR, WARNING);
        true
    }
}

impl State {
    fn start_notice(&mut self, target: Option<Entity>) {
        self.target = target;
        self.elapsed = 0.;
        self.showing = true;
    }

    fn help_target(
        &mut self,
        focus: &Res<InputFocus>,
        buttons: &Query<(Entity, &Control, Ref<Tool>, &Hovered)>,
        hidden: bool,
        dragging: bool,
    ) -> Option<Entity> {
        // A stationary pointer must not override Tab. Moving to a new button
        // can take precedence without a click.
        let hovered = buttons
            .iter()
            .find(|(_, _, _, hover)| !dragging && hover.0)
            .map(|(entity, ..)| entity);
        if focus.is_changed() && focus.get().is_some() {
            self.prefer_hover = false;
        } else if hovered.is_some() && hovered != self.hovered {
            self.prefer_hover = true;
        }
        self.hovered = hovered;
        if hidden {
            None
        } else if self.prefer_hover {
            hovered
        } else {
            focus
                .get()
                .filter(|&entity| buttons.contains(entity))
                .or(hovered)
        }
    }
}

struct Content {
    anchor: Popup,
    icon: Icon,
    title: String,
    detail: String,
    shortcut: String,
}

impl Content {
    fn action(icon: Icon, c: &Controls, rotation: bevy_voxel_anim::RotationSettings) -> Self {
        if icon == Icon::Settings {
            Self::notice(icon, c.msg_settings_title(), c.msg_settings_saved())
        } else {
            Self::notice(
                icon,
                c.msg_rotation_title(),
                presentation::rotation_label(c, rotation),
            )
        }
    }

    fn notice(icon: Icon, title: String, detail: String) -> Self {
        Self {
            anchor: Popup::Notice,
            icon,
            title,
            detail,
            shortcut: String::new(),
        }
    }

    fn help(anchor: Popup, tool: &Tool, id: Control, state: ToolState) -> Self {
        let shortcut = id.shortcut();
        Self {
            anchor,
            icon: state.icon(),
            title: tool.title.clone(),
            detail: if tool.detail == shortcut {
                String::new()
            } else {
                tool.detail.clone()
            },
            shortcut,
        }
    }

    fn photo(messages: &Hud, notice: &Notice) -> Self {
        let (title, detail) = match &notice.result {
            Ok(path) => (
                messages.msg_photo_saved(),
                path.to_string_lossy().into_owned(),
            ),
            Err(reason) => (
                messages.msg_photo_failed(),
                match reason {
                    Failure::Camera => messages.msg_photo_missing_camera(),
                    Failure::Viewport => messages.msg_photo_missing_viewport(),
                    Failure::Character => messages.msg_photo_character_not_ready(),
                    Failure::Model => messages.msg_photo_missing_model(),
                    Failure::Pixels => messages.msg_photo_missing_pixels(),
                    Failure::Technical(detail) => detail.clone(),
                },
            ),
        };
        Self::notice(Icon::Camera, title, detail)
    }
}

type Panel<'a> = (
    &'a mut Visibility,
    &'a mut UiTransform,
    &'a mut BackgroundColor,
    &'a mut BorderColor,
    &'a mut Popup,
);
type Line<'a> = (
    Has<Description>,
    Has<Detail>,
    &'a mut Text,
    &'a mut TextColor,
    &'a mut Node,
    &'a mut BackgroundColor,
);

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct View<'w, 's> {
    panel: Single<'w, 's, Panel<'static>>,
    parents: Query<'w, 's, &'static ChildOf>,
    groups: Query<'w, 's, &'static TooltipPlacement>,
    icon: Single<'w, 's, &'static mut ImageNode, With<Glyph>>,
    captions: Query<'w, 's, Line<'static>, (With<Caption>, Without<Popup>)>,
    icons: Res<'w, Icons>,
}

impl View<'_, '_> {
    fn help_anchor(&self, target: Entity) -> Option<Popup> {
        let (group, placement) = self
            .parents
            .iter_ancestors(target)
            .find_map(|id| self.groups.get(id).ok().map(|placement| (id, placement)))?;
        // A visible panel includes the brief fade while crossing a button gap.
        let continuing = *self.panel.0 != Visibility::Hidden
            && matches!(*self.panel.4, Popup::Help { group: old, .. } if group == old);
        let entrance = if continuing {
            Vec2::ZERO
        } else {
            placement.entrance_offset()
        };
        Some(Popup::Help {
            target,
            group,
            entrance,
        })
    }

    fn set(&mut self, content: Content) {
        // Keep the last help anchor through the fade, even after focus leaves.
        self.panel.4.set_if_neq(content.anchor);
        self.icon.image = self.icons.get(content.icon);
        for (title, detail, mut text, _, mut node, _) in &mut self.captions {
            let value = if title {
                &content.title
            } else if detail {
                &content.detail
            } else {
                &content.shortcut
            };
            node.display = if value.is_empty() {
                Display::None
            } else {
                Display::Flex
            };
            text.0.clone_from(value);
        }
    }

    fn animate(&mut self, elapsed: f32, duration: f32, title_colour: Color) {
        let (visibility, transform, fill, border, anchor) = &mut *self.panel;
        visibility.set_if_neq(Visibility::Inherited);
        let remaining = (1. - elapsed / POP).max(0.);
        let start = match **anchor {
            Popup::Notice => Vec2::new(0., 7.),
            Popup::Help { entrance, .. } => entrance,
        };
        let offset = start * remaining.powi(3);
        transform.set_if_neq(UiTransform::from_translation(Val2::px(offset.x, offset.y)));
        let alpha = fade_alpha(elapsed, duration);
        fill.set_if_neq(BackgroundColor(Color::srgba(
            0.09,
            0.105,
            0.145,
            0.96 * alpha,
        )));
        border.set_if_neq(BorderColor::all(EDGE.with_alpha(alpha)));
        if (self.icon.color.alpha() - alpha).abs() > f32::EPSILON {
            self.icon.color = Color::WHITE.with_alpha(alpha);
        }
        for (title, detail, _, mut colour, _, mut fill) in &mut self.captions {
            let tint = if title {
                title_colour
            } else if detail {
                Color::srgb_u8(191, 205, 226)
            } else {
                ACCENT
            };
            colour.set_if_neq(TextColor(tint.with_alpha(alpha)));
            if !title && !detail {
                fill.set_if_neq(BackgroundColor(ACCENT.with_alpha(0.12 * alpha)));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cause {
    Draw(VoxelRenderIssue),
    Raster(VoxelRasterIssue),
}

impl Cause {
    fn transient(self) -> bool {
        matches!(
            self,
            Self::Draw(
                VoxelRenderIssue::Pending
                    | VoxelRenderIssue::Incomplete
                    | VoxelRenderIssue::Arguments
            ) | Self::Raster(VoxelRasterIssue::Pending | VoxelRasterIssue::Incomplete)
        )
    }

    fn title(self, messages: &Hud) -> String {
        use VoxelRasterIssue as Issue;
        match self {
            Self::Draw(_) => messages.msg_renderer_fallback(),
            Self::Raster(Issue::Pending) => messages.msg_renderer_ultra_pending(),
            Self::Raster(Issue::Device | Issue::Binding | Issue::Dispatch) => {
                messages.msg_renderer_ultra_device()
            }
            Self::Raster(Issue::Budget) => messages.msg_renderer_ultra_budget(),
            Self::Raster(Issue::Camera | Issue::Extent | Issue::Subject) => {
                messages.msg_renderer_ultra_view()
            }
            Self::Raster(Issue::Pipeline) => messages.msg_renderer_ultra_pipeline(),
            Self::Raster(Issue::Incomplete) => messages.msg_renderer_ultra_incomplete(),
        }
    }
}

#[derive(Default)]
pub(super) struct Fallback {
    current: Option<(Option<VoxelPath>, Cause)>,
    age: f32,
    shown: bool,
    remaining: f32,
}

impl Fallback {
    fn update(&mut self, issue: Option<(Option<VoxelPath>, Cause)>, dt: f32) -> bool {
        if self.current != issue {
            self.current = issue;
            self.age = 0.;
            self.shown = false;
            self.remaining = 0.;
        }
        self.age += dt;
        self.remaining -= dt;
        if let Some((_, cause)) = issue
            && !self.shown
            && (self.age >= 1. || !cause.transient())
        {
            self.shown = true;
            self.remaining = SWITCH_ERROR + FADE;
            return true;
        }
        false
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Rendering<'w, 's> {
    status: Option<Res<'w, VoxelRenderStatus>>,
    preferences: Option<Res<'w, bevy_voxel_anim::VoxelRenderPreferences>>,
    ultra: Option<Res<'w, bevy_voxel_anim::VoxelRasterBudget>>,
    camera: Query<'w, 's, (Entity, Has<VoxelRasterCamera>), With<ViewerCamera>>,
    fallback: Local<'s, Fallback>,
}

impl Rendering<'_, '_> {
    fn show(&mut self, dt: f32, messages: &Res<Hud>, view: &mut View, blocked: bool) -> bool {
        if blocked {
            self.fallback.remaining = 0.;
            return false;
        }
        {
            let issue = self.camera.single().ok().and_then(|(camera, marked)| {
                let status = self.status.as_ref()?;
                let r = status.view(camera).filter(|r| r.expected > 0)?;
                if self.ultra.is_some() {
                    return raster_issue(marked, status.raster(camera))
                        .map(|reason| (r.active(), Cause::Raster(reason)));
                }
                if self
                    .preferences
                    .as_ref()
                    .is_some_and(|p| p.compacts_voxels())
                {
                    if status.standard(r.camera) {
                        return None;
                    }
                    return Some((
                        r.active(),
                        Cause::Draw(r.issue.unwrap_or(VoxelRenderIssue::Pending)),
                    ));
                }
                r.issue.map(|reason| (r.active(), Cause::Draw(reason)))
            });
            let changed = self.fallback.update(issue, dt);
            if self.fallback.remaining > 0.
                && let Some((path, cause)) = issue
            {
                if changed || messages.is_changed() {
                    let detail = match path {
                        Some(VoxelPath::VertexDirect) => messages.msg_renderer_vertex(),
                        Some(VoxelPath::ComputeDirect) => messages.msg_renderer_compute(),
                        Some(VoxelPath::ComputeIndirect) => messages.msg_renderer_indirect(),
                        _ => messages.msg_renderer_unavailable(),
                    };
                    view.set(Content::notice(Icon::Grid, cause.title(messages), detail));
                }
                view.animate(
                    SWITCH_ERROR + FADE - self.fallback.remaining,
                    SWITCH_ERROR,
                    WARNING,
                );
                return true;
            }
        }
        false
    }
}

#[test]
fn ultra_distinguishes_camera_rejection_from_warmup_and_clears_on_recovery() {
    let mut state = Fallback::default();
    let path = Some(VoxelPath::ComputeDirect);
    let notice = |marked| raster_issue(marked, None).map(|issue| (path, Cause::Raster(issue)));
    assert!(!state.update(notice(true), 0.1));
    assert!(state.update(notice(false), 0.1));
    assert!(!state.update(notice(false), 0.1));
    let budget = Some((path, Cause::Raster(VoxelRasterIssue::Budget)));
    assert!(state.update(budget, 0.1));
    assert!(!state.update(None, 0.1));
    assert!(state.remaining <= 0.);
    assert!(state.update(budget, 0.1));
}

#[test]
fn renderer_downgrade_is_deduplicated_and_transient_warmup_suppressed() {
    let mut state = Fallback::default();
    let pending = Some((
        Some(VoxelPath::VertexDirect),
        Cause::Draw(VoxelRenderIssue::Pending),
    ));
    assert!(!state.update(pending, 0.1));
    assert!(!state.update(None, 1.));
    assert!(!state.update(pending, 0.9));
    assert!(state.update(pending, 0.2));
    assert!(!state.update(pending, 6.));
    assert!(state.update(
        Some((
            Some(VoxelPath::ComputeDirect),
            Cause::Draw(VoxelRenderIssue::ViewRestriction)
        )),
        0.01
    ));
}

pub(super) fn update(
    mut commands: Commands,
    (time, mut state, mut rendering, mut saves): (
        Res<Time<Real>>,
        Local<State>,
        Rendering,
        SaveNotices,
    ),
    (notice, messages, rotation, controls): (
        Option<Res<Notice>>,
        Res<Hud>,
        Res<bevy_voxel_anim::RotationSettings>,
        Res<Controls>,
    ),
    (focus, search, frame, feedback): (
        Res<InputFocus>,
        Res<SearchState>,
        Res<Frame>,
        Res<Feedback>,
    ),
    toolbar: Single<&Visibility, (With<ToolPanel>, Without<Popup>)>,
    buttons: Query<(Entity, &Control, Ref<Tool>, &Hovered)>,
    mut view: View,
) {
    state.elapsed += time.delta_secs();
    saves.receive();
    if search.open
        && search.request.is_none()
        && let Some(error) = &search.error
    {
        if search.is_changed() {
            // A fresh failure, including a retry, supersedes any older notice.
            commands.remove_resource::<Notice>();
            *state = State::default();
        }
        if search.is_changed() || messages.is_changed() {
            let (title, detail) = switch_failure(&messages, error);
            view.set(Content::notice(Icon::Search, title, detail));
        }
        if state.elapsed < SWITCH_ERROR + FADE {
            view.animate(state.elapsed, SWITCH_ERROR, WARNING);
        } else {
            view.panel.0.set_if_neq(Visibility::Hidden);
        }
        return;
    }
    let hidden = **toolbar == Visibility::Hidden;
    let blocked = hidden || notice.is_some();
    if saves.show_warning(time.delta_secs(), &controls, &mut view, blocked)
        || rendering.show(time.delta_secs(), &messages, &mut view, blocked)
    {
        *state = State::default();
        return;
    }
    let target = state.help_target(&focus, &buttons, hidden, frame.drag);
    let mut title_colour = Color::WHITE;
    // The newest notification wins. Keep a simultaneous capture result visible.
    let action = saves.action(&rotation);
    let switched = action.is_some();
    let notice = notice.filter(|photo| {
        if switched && !photo.is_changed() {
            commands.remove_resource::<Notice>();
            return false;
        }
        true
    });
    if switched && notice.is_none() {
        state.action_notice = action;
        state.start_notice(target);
    }
    let duration = if let Some(notice) = &notice {
        state.action_notice = None;
        if notice.is_changed() {
            // A completion supersedes the help for the button that launched it.
            state.start_notice(target);
        }
        if notice.is_changed() || messages.is_changed() {
            view.set(Content::photo(&messages, notice));
        }
        let duration = if notice.result.is_err() {
            title_colour = WARNING;
            feedback.notice_seconds.max(SWITCH_ERROR)
        } else {
            title_colour = ACCENT;
            feedback.notice_seconds
        };
        if state.elapsed >= duration + FADE {
            commands.remove_resource::<Notice>();
        }
        duration
    } else if let Some(icon) = state.action_notice {
        if switched || controls.is_changed() {
            view.set(Content::action(icon, &controls, *rotation));
        }
        title_colour = ACCENT;
        if state.elapsed >= feedback.notice_seconds + FADE {
            state.action_notice = None;
        }
        feedback.notice_seconds
    } else {
        let changed = state.target != target;
        state.target = target;
        if let Some((entity, &id, tool, _)) = target.and_then(|entity| buttons.get(entity).ok())
            && let Some(snapshot) = tool.state
        {
            if changed && let Some(anchor) = view.help_anchor(entity) {
                state.elapsed = 0.;
                state.showing = true;
                view.set(Content::help(anchor, &tool, id, snapshot));
            } else if tool.is_changed()
                && let anchor @ Popup::Help { .. } = *view.panel.4
            {
                view.set(Content::help(anchor, &tool, id, snapshot));
            }
        } else {
            state.elapsed = state.elapsed.max(feedback.help_seconds);
        }
        feedback.help_seconds
    };
    // A modal hides feedback, but the notice keeps its original deadline.
    if state.elapsed >= duration + FADE || (hidden && notice.is_none()) {
        state.showing = false;
    }
    if state.showing && !hidden {
        view.animate(state.elapsed, duration, title_colour);
    } else {
        view.panel.0.set_if_neq(Visibility::Hidden);
    }
}
