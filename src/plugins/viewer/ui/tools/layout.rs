//! Persistent toolbar groups. Switch visibility without rebuilding bindings.
use super::*;
use placement::TooltipPlacement;

#[derive(Component, Clone, Copy)]
pub(super) enum Part {
    Corner,
    Rail,
    GridOnly,
    Special { show_rot_cycle: bool },
    Dock,
    DockPanel,
    Caption(Control),
    Image(Control),
    Button(Control),
}

fn part(part: Part) -> impl Scene {
    bsn! { part }
}

fn playback_button(id: Control) -> bool {
    matches!(
        id,
        Control::PrevModel
            | Control::NextModel
            | Control::Previous
            | Control::Back
            | Control::Play
            | Control::Step
            | Control::Next
            | Control::Loop
    )
}

pub(super) fn display_tools(
    icons: &Icons,
    show_rot_cycle: bool,
    show_opacity: bool,
    show_settings: bool,
) -> impl Scene {
    let settings = show_settings.then(|| bsn_list! { @tool_button(icons, Control::Settings) });
    bsn! {
        ToolPanel TabGroup Hovered
        Node {position_type:PositionType::Absolute,width:percent(100),height:percent(100)}
        Pickable::IGNORE
        Children [
            @panel()
            Pickable::default()
            TooltipPlacement::LeftOfPanel
            Node {position_type:PositionType::Absolute, right:px(12),top:px(12)}
            Children [
                @row()
                Children [
                    @tool_button(icons,Control::Search)
                    --
                    @tool_button(icons,Control::Help)
                    --
                    @tool_button(icons,Control::Language)
                    --
                    {settings}
                ]
            ]
            --
            @rail(icons, show_rot_cycle, show_opacity)
            --
            @playback(icons)
            --
            @panel()
            Pickable::default()
            TooltipPlacement::AboveRight
            @part(Part::Corner)
            Node {position_type:PositionType::Absolute,right:px(12),bottom:px(12)}
            Children [
                @row()
                Children [
                    @tool_button(icons,Control::Grid)
                    --
                    @tool_button(icons,Control::Fullscreen)
                    --
                    @tool_button(icons,Control::Hud)
                ]
            ]
        ]
    }
}

fn rail(icons: &Icons, show_rot_cycle: bool, show_opacity: bool) -> impl Scene {
    let special = Part::Special { show_rot_cycle };
    let rotation = show_rot_cycle.then(|| bsn_list! { @tool_button(icons, Control::Rotation) });
    let opacity = show_opacity.then(|| bsn_list! { @tool_button(icons, Control::Opacity) });
    bsn! {
        @part(Part::Rail)
        Node {position_type:PositionType::Absolute,right:px(12),top:px(96),bottom:px(96),justify_content:JustifyContent::Center,flex_direction:FlexDirection::Column}
        Pickable::IGNORE
        Children [
            @panel()
            Pickable::default()
            TooltipPlacement::LeftOfRow
            Node {row_gap:px(6),flex_shrink:0.}
            Children [
                @label("") Localized::<Text,Controls>::new(|c|c.msg_camera_heading())
                ThemeTextColor(tokens::TEXT_DIM)
                --
                @row() Children [
                    @tool_button(icons,Control::Up)
                    --
                    @tool_button(icons,Control::Forward)
                    --
                    @tool_button(icons,Control::Down)
                ]
                --
                @row() Children [
                    @tool_button(icons,Control::Left)
                    --
                    @tool_button(icons,Control::Backward)
                    --
                    @tool_button(icons,Control::Right)
                ]
                --
                @row() @part(Part::GridOnly) Children [
                    @tool_button(icons,Control::Capture)
                    --
                    @tool_button(icons,Control::Fast)
                ]
                --
                @row() @part(Part::GridOnly) Children [
                    @tool_button(icons,Control::Slower)
                    --
                    @tool_button(icons,Control::Faster)
                ]
                --
                @label("") Localized::<Text,Controls>::new(|c|c.msg_display_heading())
                ThemeTextColor(tokens::TEXT_DIM)
                --
                @row() Children [
                    @tool_button(icons,Control::Skeleton)
                    --
                    @tool_button(icons,Control::BindPose)
                ]
                --
                @row() Children [
                    @tool_button(icons,Control::Colours)
                    --
                    @tool_button(icons,Control::Sync)
                ]
                --
                @label("") @part(special) Localized::<Text,Controls>::new(|c|c.msg_special_heading())
                ThemeTextColor(tokens::TEXT_DIM)
                --
                @row() @part(special) Children [
                    {rotation}
                    --
                    {opacity}
                    --
                    @tool_button(icons,Control::Photo)
                ]
            ]
        ]
    }
}

fn playback(icons: &Icons) -> impl Scene {
    bsn! {
        @part(Part::Dock)
        Node {position_type:PositionType::Absolute,bottom:px(12),left:px(0),right:px(0),justify_content:JustifyContent::Center}
        Pickable::IGNORE
        Children [
            @panel()
            Pickable::default()
            TooltipPlacement::AboveButton
            @part(Part::DockPanel)
            Node { flex_direction:FlexDirection::Row,column_gap:px(GAP),flex_wrap:FlexWrap::Wrap,justify_content:JustifyContent::Center }
            Children [
                @tool_button(icons,Control::PrevModel)
                --
                @tool_button(icons,Control::NextModel)
                --
                @tool_button(icons,Control::Previous)
                --
                @tool_button(icons,Control::Back)
                --
                @tool_button(icons,Control::Play)
                --
                @tool_button(icons,Control::Step)
                --
                @tool_button(icons,Control::Next)
                --
                @tool_button(icons,Control::Loop)
            ]
        ]
    }
}

pub(super) fn arrange(
    viewport: super::super::ViewerViewport,
    mode: Res<ViewerMode>,
    diagnostics: Option<Res<bevy_voxel_anim::diagnostics::VisibilityDiagnostics>>,
    mut nodes: Query<(&Part, &mut Node, &mut Visibility)>,
    added: Query<(), Added<ToolPanel>>,
    mut previous: Local<(Vec2, bool)>,
) {
    let current = viewport.size().unwrap_or(Vec2::new(1280., 720.));
    let extra_line =
        diagnostics.is_some_and(|d| d.mode != bevy_voxel_anim::diagnostics::VisibilityMode::Off);
    if *previous == (current, extra_line) && !mode.is_changed() && added.is_empty() {
        return;
    }
    *previous = (current, extra_line);
    let grid = *mode == ViewerMode::StressTest;
    let compact = current.y < 770. || current.x < 920.;
    let small = current.y < 580. || (grid && current.y < 690.);
    let height = if small {
        42
    } else if compact {
        52
    } else {
        64
    };
    let width = if compact { 52 } else { 62 };
    // Leave the stats line clear. On short windows put playback badges beside
    // their icons to keep the dock below the feet without moving the camera.
    let stats_height = if extra_line { 40 } else { 20 };
    let lift = if current.x < 920. { stats_height } else { 0 };
    let inline = |id| current.y < 820. && playback_button(id);
    for (&part, mut node, mut vis) in &mut nodes {
        match part {
            Part::Dock => {
                node.right = px(if current.x < 1060. { 240 } else { 0 });
                node.bottom = px(if current.x < 1920. {
                    12 + stats_height
                } else {
                    12
                });
            }
            Part::DockPanel => {
                node.padding = UiRect::all(px(if current.y < 820. { 4. } else { GAP }));
            }
            Part::Corner => node.bottom = px(12 + lift),
            Part::Rail => node.bottom = px(96 + lift),
            Part::Caption(id) => {
                node.flex_direction = if inline(id) {
                    FlexDirection::Row
                } else {
                    FlexDirection::Column
                };
            }
            Part::Image(id) => {
                let icon_size = px(if small || inline(id) {
                    16
                } else if compact {
                    24
                } else {
                    32
                });
                node.width = icon_size;
                node.height = icon_size;
            }
            Part::Button(id) => {
                node.height = px(if inline(id) { 32 } else { height });
                node.width = px(match id {
                    Control::Play if inline(id) => 84,
                    Control::Play => 68,
                    Control::Language => 112,
                    _ if inline(id) => 56,
                    _ => width,
                });
            }
            Part::GridOnly | Part::Special { .. } => {}
        }
        let hide = match part {
            Part::GridOnly => !grid,
            Part::Special { show_rot_cycle } => grid && !show_rot_cycle,
            Part::Button(
                Control::PrevModel | Control::NextModel | Control::Photo | Control::Opacity,
            ) => grid,
            Part::Button(_) => false,
            _ => continue,
        };
        node.display = if hide { Display::None } else { Display::Flex };
        *vis = if hide {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}
