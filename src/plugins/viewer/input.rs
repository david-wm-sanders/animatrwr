//! One persistent controller samples physical and widget bindings before viewer dispatch.
use super::{
    AnimationViewer, ViewerMode, ViewerSet,
    benchmark::BenchmarkProgress,
    photo::{Saving, Snapshot},
    ui::SearchState,
};
use bevy::{
    input_focus::InputFocus,
    prelude::*,
    window::{MonitorSelection, PrimaryWindow, WindowMode},
};
use bevy_enhanced_input::prelude::*;
use bevy_voxel_anim::{VoxelRenderSettings, components::AnimationPlayer};
use rwr_catalog::integration::{CatalogLoading, LoadedCatalog};
use std::collections::HashMap;

#[derive(Component, Clone, Default)]
struct Interactive;
#[derive(Component, Clone, Default)]
struct Playback;
#[derive(Component, Clone, Default)]
struct SingleView;
#[derive(Component, Clone, Default)]
struct GridView;
#[derive(Component, Clone, Default)]
struct CameraInput;
#[derive(Component, Clone, Default)]
struct Toolbar;
#[derive(Component, Clone, Default)]
struct Menu;

/// Duration of a camera button tap.
pub(super) const TAP_SECONDS: f32 = 1. / 12.;

mod motion;
pub(super) mod picker;
use motion::{read_motion, stage_motion};
use picker::Picker;

#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dialog {
    #[default]
    Closed,
    Help,
    Languages,
    Opacity,
    Settings,
    ConfirmQuit,
}

macro_rules! shortcuts {
    ($($name:ident),* $(,)?) => {$(
        #[derive(InputAction)]
        #[action_output(bool)]
        pub(super) struct $name;
    )*};
}
shortcuts!(
    ToggleFullscreen,
    ChangeView,
    ToggleColours,
    CycleRotation,
    CycleVisibility,
    ShowOpacity,
    ShowSettings,
    TakePhoto,
    TogglePlayback,
    PreviousClip,
    NextClip,
    WidgetSpace,
    Find,
    ShowHelp,
    HideHud,
    ShowSkeleton,
    BindPose,
    ToggleSync,
    LoopClip,
    StepBack,
    StepForward,
    PrevModel,
    NextModel,
    GrabPointer,
    SnapFront,
    SnapSide,
    SnapTop,
    Language,
    IncreaseSpeed,
    DecreaseSpeed,
    RequestQuit,
    ConfirmQuit,
    Dismiss
);

/// Stable IDs used by actions, tool scenes and typed presentation.
#[derive(Message, Component, Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub(super) enum Control {
    Grid,
    Fullscreen,
    Colours,
    Rotation,
    Diagnostics,
    Opacity,
    Settings,
    Play,
    Previous,
    Next,
    Photo,
    Left,
    Right,
    Search,
    Help,
    Hud,
    Skeleton,
    BindPose,
    Sync,
    Loop,
    Back,
    Step,
    PrevModel,
    NextModel,
    Capture,
    Front,
    Side,
    Top,
    Fast,
    Up,
    Down,
    Forward,
    Backward,
    Faster,
    Slower,
    Language,
}

impl Control {
    pub fn keys(self) -> &'static [KeyCode] {
        match self {
            Self::Search => &[KeyCode::KeyF],
            Self::Help => &[KeyCode::F1],
            Self::Hud => &[KeyCode::KeyH],
            Self::Skeleton => &[KeyCode::KeyG],
            Self::BindPose => &[KeyCode::KeyB],
            Self::Sync => &[KeyCode::KeyV],
            Self::Loop => &[KeyCode::KeyL],
            Self::Back => &[KeyCode::Comma],
            Self::Step => &[KeyCode::Period],
            Self::PrevModel => &[KeyCode::KeyK],
            Self::NextModel | Self::Capture => &[KeyCode::KeyM],

            Self::Front => &[KeyCode::Numpad1],
            Self::Side => &[KeyCode::Numpad3],
            Self::Top => &[KeyCode::Numpad7],
            Self::Fast => &[KeyCode::ShiftLeft],
            Self::Up => &[KeyCode::KeyQ],
            Self::Down => &[KeyCode::KeyE],
            Self::Forward => &[KeyCode::KeyW],
            Self::Backward => &[KeyCode::KeyS],
            Self::Faster | Self::Slower | Self::Language => &[],
            Self::Grid => &[KeyCode::KeyX],
            Self::Fullscreen => &[KeyCode::F11],
            Self::Colours => &[KeyCode::KeyC],
            Self::Rotation => &[KeyCode::F6],
            Self::Diagnostics => &[KeyCode::F7],
            Self::Opacity => &[KeyCode::F8],
            Self::Settings => &[KeyCode::F10],
            Self::Play => &[KeyCode::Space],
            Self::Previous => &[KeyCode::KeyP, KeyCode::ArrowLeft],
            Self::Next => &[KeyCode::KeyN, KeyCode::ArrowRight],
            Self::Photo => &[KeyCode::F12],
            Self::Left => &[KeyCode::KeyA],
            Self::Right => &[KeyCode::KeyD],
        }
    }

    pub fn badge(self) -> String {
        match self {
            Self::Back => ",",
            Self::Step => ".",
            Self::Fast => "Shift",
            Self::Faster => "+",
            Self::Slower => "-",
            Self::Language => "",
            _ => {
                return format!("{:?}", self.keys()[0])
                    .trim_start_matches("Key")
                    .to_owned();
            }
        }
        .to_owned()
    }

    pub fn shortcut(self) -> String {
        if self.keys().len() <= 1 {
            return self.badge();
        }
        self.keys()
            .iter()
            .map(|key| format!("{key:?}").trim_start_matches("Key").to_owned())
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unavailable {
    SingleOnly,
    NoAlternatives,
    Busy,
    Loading,
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Availability<'w, 's> {
    mode: Res<'w, ViewerMode>,
    loading: Res<'w, CatalogLoading>,
    catalog: Res<'w, LoadedCatalog>,
    players: Query<'w, 's, (), With<AnimationPlayer>>,
    snapshot: Option<Res<'w, Snapshot>>,
    saving: Option<Res<'w, Saving>>,
}
impl Availability<'_, '_> {
    pub fn reason(&self, id: Control) -> Option<Unavailable> {
        match id {
            Control::Photo | Control::Opacity | Control::PrevModel | Control::NextModel
                if *self.mode != ViewerMode::SingleModel =>
            {
                Some(Unavailable::SingleOnly)
            }
            Control::Photo | Control::Search
                if self.snapshot.is_some() || self.saving.is_some() =>
            {
                Some(Unavailable::Busy)
            }
            Control::Photo if !self.loading.finished => Some(Unavailable::Loading),
            Control::Grid if self.catalog.models.is_empty() => Some(Unavailable::Loading),
            Control::PrevModel | Control::NextModel if self.catalog.models.len() < 2 => {
                Some(Unavailable::NoAlternatives)
            }
            Control::Fullscreen
            | Control::Diagnostics
            | Control::Hud
            | Control::Search
            | Control::Help
            | Control::Settings
            | Control::Language
            | Control::Sync
            | Control::NextModel
            | Control::PrevModel => None,
            _ if self.players.is_empty() => Some(Unavailable::Loading),
            _ => None,
        }
    }
}

#[derive(Resource, Default)]
struct VirtualInputs(HashMap<Control, CustomInput>);

#[cfg(test)]
pub(super) fn registered_controls(world: &World) -> impl Iterator<Item = Control> {
    world.resource::<VirtualInputs>().0.keys().copied()
}

#[derive(Resource, Default)]
pub(super) struct Frame {
    requests: Vec<Control>,
    pub interactive: bool,
    /// Signed seconds at the viewer's horizontal orbit speed.
    pub horizontal: f32,
    pub vertical: f32,
    pub forward: f32,
    pub drag: bool,
    pub delta: Vec2,
    pub wheel: f32,
    pub modifiers: Modifiers,
}
#[derive(Default)]
pub(super) struct Modifiers {
    pub fast: bool,
    pub reverse: bool,
}

impl Frame {
    pub fn camera_active(&self) -> bool {
        self.interactive
            && ![
                Control::Grid,
                Control::Search,
                Control::Help,
                Control::Opacity,
                Control::Settings,
                Control::Language,
            ]
            .into_iter()
            .any(|id| self.has(id))
    }
    pub fn has(&self, id: Control) -> bool {
        self.requests.contains(&id)
    }

    pub fn take_photo(&mut self) -> bool {
        let Some(index) = self.requests.iter().position(|id| *id == Control::Photo) else {
            return false;
        };
        self.requests.remove(index);
        true
    }
}

#[derive(SystemSet, Clone, Debug, Eq, PartialEq, Hash)]
pub(super) struct CollectInput;

pub(super) fn register(app: &mut App) {
    if !app.is_plugin_added::<EnhancedInputPlugin>() {
        app.add_plugins(EnhancedInputPlugin);
    }
    app.add_input_context::<Interactive>()
        .add_input_context::<Playback>()
        .add_input_context::<SingleView>()
        .add_input_context::<Toolbar>()
        .add_input_context::<GridView>()
        .add_input_context::<Menu>()
        .add_input_context::<Picker>()
        .init_resource::<picker::PickerInput>()
        .add_input_context::<CameraInput>()
        .init_resource::<Dialog>()
        .init_resource::<WindowedSize>()
        .init_resource::<Frame>()
        .add_message::<Control>()
        .add_systems(Startup, spawn_controller)
        .add_systems(
            PreUpdate,
            (sync_activity, stage_buttons, stage_motion)
                .chain()
                .after(bevy::picking::PickingSystems::Last)
                .after(bevy::input_focus::InputFocusSystems::Dispatch)
                .before(EnhancedInputSystems::Update),
        )
        .add_systems(
            PreUpdate,
            (quit_shortcuts, collect, read_motion, picker::collect)
                .chain()
                .after(EnhancedInputSystems::Apply)
                .in_set(CollectInput),
        )
        .add_systems(
            Update,
            revalidate
                .after(ViewerSet::Search)
                .before(ViewerSet::Shortcuts),
        )
        .add_systems(
            Update,
            (toggle_fullscreen, toggle_colours).in_set(ViewerSet::Shortcuts),
        );
}

fn shortcut<A: InputAction<Output = bool>>(id: Control, custom: CustomInput) -> impl Scene {
    let key = id.keys()[0];
    bsn! {
        Action::<A>::new()
        ActionSettings { consume_input: true }
        id
        Bindings [
            Binding(key)
            --
            Binding(Binding::Custom(custom))
        ]
    }
}

fn alias<A: InputAction<Output = bool>>(id: Control, custom: CustomInput) -> impl Scene {
    let key = id.keys()[0];
    let alternate = id.keys()[1];
    bsn! {
        Action::<A>::new()
        ActionSettings { consume_input: true }
        id
        Bindings [
            Binding(key)
            --
            Binding(alternate)
            --
            Binding(Binding::Custom(custom))
        ]
    }
}

fn menu_bindings() -> impl Scene {
    bsn! {
        Menu
        ContextPriority::<Menu>::new(6)
        Actions<Menu> [
            Action::<ConfirmQuit>::new()
            Bindings [ Binding(KeyCode::KeyY) ]
            --
            Action::<Dismiss>::new()
            ActionSettings {consume_input:true}
            Bindings [ Binding(KeyCode::Escape) -- Binding(KeyCode::F1) -- Binding(KeyCode::F8) -- Binding(KeyCode::F10) ]
        ]
        Toolbar
        ContextPriority::<Toolbar>::new(5)
        Actions<Toolbar> [
            Action::<WidgetSpace>::new()
            ActionSettings { consume_input: true }
            Bindings [ Binding(KeyCode::Space) ]
        ]
    }
}

/// Keep optional actions and their F1 entries under the same conditions.
#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct OptionalControls<'w> {
    settings: Option<Res<'w, super::settings::ViewerSettings>>,
    cycle: Option<Res<'w, super::ShowRotationCycle>>,
    diagnostics: Option<Res<'w, bevy_voxel_anim::diagnostics::VisibilityDiagnostics>>,
    preferences: Res<'w, bevy_voxel_anim::VoxelRenderPreferences>,
}

impl OptionalControls<'_> {
    pub fn enabled(&self, control: Control) -> bool {
        match control {
            Control::Rotation => self.cycle.is_some(),
            Control::Settings => self.settings.is_some(),
            Control::Diagnostics => self.diagnostics.is_some(),
            Control::Opacity => {
                self.preferences.path() == bevy_voxel_anim::VoxelPath::ComputeDirect
            }
            _ => true,
        }
    }
}

fn single_bindings<F: FnMut(Control) -> CustomInput>(
    bind: &mut F,
    show_opacity: bool,
) -> impl Scene + use<F> {
    let opacity = show_opacity.then(|| {
        bsn_list! {
            @shortcut::<ShowOpacity>(Control::Opacity, bind(Control::Opacity))
        }
    });
    bsn! {
        SingleView
        ContextPriority::<SingleView>::new(2)
        Actions<SingleView> [
            {opacity}
            --
            @shortcut::<TakePhoto>(Control::Photo, bind(Control::Photo))
            --
            @shortcut::<PrevModel>(Control::PrevModel, bind(Control::PrevModel))
            --
            @shortcut::<NextModel>(Control::NextModel, bind(Control::NextModel))
        ]
    }
}

fn spawn_controller(
    mut commands: Commands,
    mut inputs: ResMut<CustomInputs>,
    optional: OptionalControls,
) {
    let mut virtuals = VirtualInputs::default();
    let mut bind = |id| {
        *virtuals
            .0
            .entry(id)
            .or_insert_with(|| inputs.register_input())
    };
    let visibility = optional.enabled(Control::Diagnostics).then(|| {
        bsn_list! {
            @shortcut::<CycleVisibility>(Control::Diagnostics, bind(Control::Diagnostics))
        }
    });
    let rotation = optional.enabled(Control::Rotation).then(|| {
        bsn_list! {
            @shortcut::<CycleRotation>(Control::Rotation, bind(Control::Rotation))
        }
    });
    let settings = optional.enabled(Control::Settings).then(|| {
        bsn_list! {
            @shortcut::<ShowSettings>(Control::Settings, bind(Control::Settings))
        }
    });
    let single = single_bindings(&mut bind, optional.enabled(Control::Opacity));
    let camera = motion::bindings(&mut bind);
    let picker = picker::bindings();
    let faster = bind(Control::Faster);
    let slower = bind(Control::Slower);
    let language = bind(Control::Language);
    let (language_id, faster_id, slower_id) = (Control::Language, Control::Faster, Control::Slower);
    commands.spawn_scene(bsn! {
        @camera
        @picker
        Interactive
        ContextPriority::<Interactive>::new(0)
        Actions<Interactive> [
            Action::<RequestQuit>::new()
            Bindings [ Binding(KeyCode::Escape) ]
            --
            @shortcut::<ChangeView>(Control::Grid, bind(Control::Grid))
            --
            @shortcut::<ToggleFullscreen>(Control::Fullscreen, bind(Control::Fullscreen))
            --
            @shortcut::<ToggleColours>(Control::Colours, bind(Control::Colours))
            --
            {rotation}
            --
            {visibility}
            --
            {settings}
            --
            @shortcut::<Find>(Control::Search, bind(Control::Search))
            --
            @shortcut::<ShowHelp>(Control::Help, bind(Control::Help))
            --
            @shortcut::<HideHud>(Control::Hud, bind(Control::Hud))
            --
            @shortcut::<ShowSkeleton>(Control::Skeleton, bind(Control::Skeleton))
            --
            @shortcut::<BindPose>(Control::BindPose, bind(Control::BindPose))
            --
            @shortcut::<ToggleSync>(Control::Sync, bind(Control::Sync))
            --
            Action::<Language>::new() language_id Bindings [ Binding(Binding::Custom(language)) ]
        ]
        Playback
        ContextPriority::<Playback>::new(1)
        Actions<Playback> [
            @shortcut::<TogglePlayback>(Control::Play, bind(Control::Play))
            --
            @alias::<PreviousClip>(Control::Previous, bind(Control::Previous))
            --
            @alias::<NextClip>(Control::Next, bind(Control::Next))
            --
            @shortcut::<LoopClip>(Control::Loop, bind(Control::Loop))
            --
            @shortcut::<StepBack>(Control::Back, bind(Control::Back))
            --
            @shortcut::<StepForward>(Control::Step, bind(Control::Step))
        ]
        @single
        GridView
        ContextPriority::<GridView>::new(3)
        Actions<GridView> [
            Action::<IncreaseSpeed>::new() faster_id Bindings [ Binding(Binding::Custom(faster)) ]
            --
            Action::<DecreaseSpeed>::new() slower_id Bindings [ Binding(Binding::Custom(slower)) ]
            --
            @shortcut::<GrabPointer>(Control::Capture, bind(Control::Capture))
            --
            @shortcut::<SnapFront>(Control::Front, bind(Control::Front))
            --
            @shortcut::<SnapSide>(Control::Side, bind(Control::Side))
            --
            @shortcut::<SnapTop>(Control::Top, bind(Control::Top))
        ]
        @menu_bindings()
    });
    commands.insert_resource(virtuals);
}

#[derive(bevy::ecs::system::SystemParam)]
struct InputOwner<'w, 's> {
    timed: Option<Res<'w, BenchmarkProgress>>,
    window: Option<Single<'w, 's, &'static Window, With<PrimaryWindow>>>,
    search: Res<'w, SearchState>,
    dialog: Res<'w, Dialog>,
    mode: Res<'w, ViewerMode>,
    focus: Option<Res<'w, InputFocus>>,
    tools: Query<'w, 's, (), (With<Control>, With<bevy::ui_widgets::Button>)>,
}

type Activity<'a> = (
    Entity,
    &'a ContextActivity<Interactive>,
    &'a ContextActivity<SingleView>,
    &'a ContextActivity<GridView>,
    &'a ContextActivity<Toolbar>,
    &'a ContextActivity<Menu>,
    &'a ContextActivity<Picker>,
);

fn sync_activity(mut commands: Commands, owner: InputOwner, context: Single<Activity>) {
    let InputOwner {
        window,
        timed,
        dialog,
        mode,
        search,
        focus,
        tools,
    } = owner;
    let enabled = timed.is_none() && window.is_none_or(|w| w.focused);
    let available = enabled && !search.open;
    let active = available && *dialog == Dialog::Closed;
    let (entity, shared, single, grid, toolbar, menu, picker) = *context;
    let mut controller = commands.entity(entity);
    let picking = enabled && search.open;
    if **picker != picking {
        controller.insert(ContextActivity::<Picker>::new(picking));
    }
    let in_menu = available && *dialog != Dialog::Closed;
    if **menu != in_menu {
        controller.insert(ContextActivity::<Menu>::new(in_menu));
    }
    if **shared != active {
        controller.insert((
            ContextActivity::<Interactive>::new(active),
            ContextActivity::<Playback>::new(active),
            ContextActivity::<CameraInput>::new(active),
        ));
    }
    let single_active = active && *mode == ViewerMode::SingleModel;
    if **single != single_active {
        controller.insert(ContextActivity::<SingleView>::new(single_active));
    }
    let grid_active = active && *mode == ViewerMode::StressTest;
    if **grid != grid_active {
        controller.insert(ContextActivity::<GridView>::new(grid_active));
    }
    let focused = active
        && focus
            .and_then(|f| f.get())
            .is_some_and(|e| tools.contains(e));
    if **toolbar != focused {
        controller.insert(ContextActivity::<Toolbar>::new(focused));
    }
}

fn stage_buttons(
    activity: Single<&ContextActivity<Interactive>>,
    viewer: Res<AnimationViewer>,
    mut clicks: MessageReader<Control>,
    bindings: Res<VirtualInputs>,
    mut inputs: ResMut<CustomInputs>,
) {
    for id in clicks.read() {
        if ***activity
            && viewer.show_ui
            && let Some(input) = bindings.0.get(id)
        {
            inputs.insert(*input, true.into());
        }
    }
}

// Read every frame so the opening gesture (including a simultaneous Y) cannot
// answer its own prompt. Menu owns the entire cancellation frame.
fn quit_shortcuts(
    mut dialog: ResMut<Dialog>,
    activity: Single<(&ContextActivity<Interactive>, &ContextActivity<Menu>)>,
    request: Single<&TriggerState, With<Action<RequestQuit>>>,
    confirm: Single<&TriggerState, With<Action<ConfirmQuit>>>,
    mut keyboard: MessageReader<bevy::input::keyboard::KeyboardInput>,
    mut exit: MessageWriter<AppExit>,
) {
    let (interactive, menu) = *activity;
    let mut escape = false;
    let mut yes = false;
    let mut cancel = false;
    for event in keyboard
        .read()
        .filter(|key| key.state.is_pressed() && !key.repeat)
    {
        escape |= event.key_code == KeyCode::Escape;
        yes |= event.key_code == KeyCode::KeyY;
        cancel |= event.key_code != KeyCode::KeyY;
    }
    if **interactive && escape && **request == TriggerState::Fired {
        *dialog = Dialog::ConfirmQuit;
    } else if **menu && *dialog == Dialog::ConfirmQuit {
        if cancel {
            *dialog = Dialog::Closed;
        } else if yes && **confirm == TriggerState::Fired {
            exit.write(AppExit::Success);
        }
    }
}

fn collect(
    (activity, dialog): (Single<&ContextActivity<Interactive>>, Res<Dialog>),
    mut frame: ResMut<Frame>,
    actions: Query<(&Control, &TriggerState)>,
    keys: Res<ButtonInput<KeyCode>>,
    bindings: Res<VirtualInputs>,
    mut inputs: ResMut<CustomInputs>,
    mut grid: MessageWriter<super::ToggleGrid>,
) {
    frame.requests.clear();
    frame.interactive = ***activity && *dialog == Dialog::Closed;
    if frame.interactive {
        for (&id, &state) in &actions {
            // Resolve consumption through the action first. Bevy's press edges
            // distinguish two taps on adjacent frames even with no idle sample.
            if state == TriggerState::Fired
                && (keys.any_just_pressed(id.keys().iter().copied())
                    || bindings
                        .0
                        .get(&id)
                        .is_some_and(|input| inputs.contains_key(input)))
            {
                frame.requests.push(id);
            }
        }
        frame.requests.sort_unstable();
        frame.requests.dedup();
        if frame.has(Control::Grid) {
            frame.requests.retain(|id| *id == Control::Grid);
            grid.write(super::ToggleGrid);
        }
    }
    for id in bindings.0.values() {
        inputs.remove(id);
    }
}

fn revalidate(
    mut frame: ResMut<Frame>,
    availability: Availability,
    search: Res<SearchState>,
    mut dialog: ResMut<Dialog>,
    dismiss: Single<&TriggerState, With<Action<Dismiss>>>,
    keys: Res<ButtonInput<KeyCode>>,
) {
    let close_key = match *dialog {
        Dialog::Opacity => KeyCode::F8,
        Dialog::Settings => KeyCode::F10,
        Dialog::Help | Dialog::Languages => KeyCode::F1,
        Dialog::Closed | Dialog::ConfirmQuit => KeyCode::Escape,
    };
    if !matches!(*dialog, Dialog::Closed | Dialog::ConfirmQuit)
        && **dismiss == TriggerState::Fired
        && keys.any_just_pressed([close_key, KeyCode::Escape])
    {
        *dialog = Dialog::Closed;
    }
    if search.open || availability.mode.is_changed() {
        frame.requests.clear();
    } else {
        frame
            .requests
            .retain(|&id| availability.reason(id).is_none());
        if let Some(open) = [
            (Control::Help, Dialog::Help),
            (Control::Language, Dialog::Languages),
            (Control::Opacity, Dialog::Opacity),
            (Control::Settings, Dialog::Settings),
        ]
        .into_iter()
        .find_map(|(control, target)| frame.has(control).then_some(target))
        {
            *dialog = open;
            frame.requests.clear();
        }
    }
}

fn toggle_colours(
    frame: Res<Frame>,
    mut settings: ResMut<VoxelRenderSettings>,
    mut remember: MessageWriter<super::settings::autosave::Remember>,
) {
    if frame.has(Control::Colours) {
        settings.bone_colors = !settings.bone_colors;
        remember.write(super::settings::autosave::Remember::BoneColours(
            settings.bone_colors,
        ));
    }
}

/// F11 remembers manual resizes for this session without saving them.
#[derive(Resource, Default)]
pub(super) struct WindowedSize(pub Option<UVec2>);

fn toggle_fullscreen(
    frame: Res<Frame>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
    mut last_size: ResMut<WindowedSize>,
    preferences: Option<Res<super::settings::ViewerPreferences>>,
) {
    if !frame.has(Control::Fullscreen) {
        return;
    }
    if window.mode == WindowMode::Windowed {
        last_size.0 = Some(window.physical_size());
        window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
    } else {
        let size = last_size
            .0
            .or_else(|| preferences.map(|p| UVec2::from_array(p.window_size)))
            .unwrap_or(UVec2::new(1280, 720));
        window.mode = WindowMode::Windowed;
        window.resolution.set_physical_resolution(size.x, size.y);
    }
}
