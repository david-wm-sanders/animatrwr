//! Viewer dialogs share one modal input context.
mod opacity;
mod settings;
use super::*;
use crate::plugins::viewer::i18n::{LanguageSwitch, Languages, Locale, choices, native_name};
use bevy::{
    feathers::controls::FeathersButton, input_focus::FocusCause, picking::pointer::PointerButton,
};

#[derive(Component, Default, Clone)]
struct MenuRoot;

#[derive(Component, Message, Clone, Copy, PartialEq)]
enum Choice {
    Close,
    Quit,
    Language(Option<Locale>),
}

pub(super) fn register(app: &mut App) {
    opacity::register(app);
    settings::register(app);
    app.add_message::<Choice>()
        .add_systems(
            Update,
            apply_choice.before(crate::plugins::viewer::ViewerSet::Shortcuts),
        )
        .add_systems(
            Update,
            show_menu.after(bevy_voxel_anim::VoxelAnimSet::Animate),
        );
}

fn show_menu(
    mut commands: Commands,
    dialog: Res<Dialog>,
    controls: Res<Controls>,
    (mode, optional): (
        Res<ViewerMode>,
        crate::plugins::viewer::input::OptionalControls,
    ),
    existing: Query<Entity, With<MenuRoot>>,
    mut focus: ResMut<InputFocus>,
    (change, preferences): (
        Res<LanguageSwitch>,
        Option<Res<crate::plugins::viewer::settings::ViewerPreferences>>,
    ),
) {
    if !dialog.is_changed() && !change.is_changed() && !controls.is_changed() {
        return;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
        focus.clear();
    }
    let title = match *dialog {
        Dialog::Closed | Dialog::Settings => return,
        Dialog::Help => controls.msg_help_keyboard_shortcuts(),
        Dialog::Languages => controls.msg_language_picker(),
        Dialog::Opacity => {
            opacity::open(&mut commands, &controls, &mut focus);
            return;
        }
        Dialog::ConfirmQuit => controls.msg_quit_confirm_title(),
    };
    focus.clear();
    let grid = *mode == ViewerMode::StressTest;
    let root = commands
        .spawn_scene(bsn! {
            MenuRoot
            TabGroup
            GlobalZIndex(10)
            Node {position_type:PositionType::Absolute,width:percent(100),height:percent(100),
                align_items:AlignItems::Center, justify_content:JustifyContent::Center}
            BackgroundColor(Color::srgba(0.02,0.03,0.06,0.84))
        })
        .id();
    let body = commands
        .spawn_scene(bsn! {
            ChildOf(root)
            @panel()
            Pickable::default()
            Node {max_width:percent(98),padding:UiRect::all(px(20)),row_gap:px(14)}
            Children [
                @label(title)
                ThemeTextColor(tokens::TEXT_DIM)
                TextFont {font_size:FontSize::Px(19.)}
            ]
        })
        .id();
    if *dialog == Dialog::ConfirmQuit {
        let no = quit_buttons(&mut commands, body, &controls);
        focus.set(no, FocusCause::Auto);
        return;
    }
    if *dialog == Dialog::Help {
        let (left, right) = reference(&controls, grid, |id| optional.enabled(id));
        commands.spawn_scene(bsn! {
            ChildOf(body)
            Node {column_gap:px(26)}
            Children [
                @label(left)
                --
                @label(right)
            ]
        });
    } else {
        let selected = preferences.and_then(|p| {
            p.language
                .map(crate::plugins::viewer::ViewerLanguage::locale)
        });
        for choice in std::iter::once(None).chain(choices().map(Some)) {
            let name = choice.map_or_else(
                || controls.msg_language_system(),
                |locale| native_name(locale).to_owned(),
            );
            let id = commands
                .spawn_scene(button(Choice::Language(choice), name))
                .insert(ChildOf(body))
                .id();
            if choice == selected {
                focus.set(id, FocusCause::Auto);
            }
        }
        if change.failed {
            let message = controls.msg_language_switch_failed();
            commands.spawn_scene(bsn! { ChildOf(body) @label(message) });
        }
    }
    commands
        .spawn_scene(button(
            Choice::Close,
            controls.msg_shortcut_label(controls.msg_dialog_close(), "Esc"),
        ))
        .insert(ChildOf(body));
}

fn quit_buttons(commands: &mut Commands, body: Entity, controls: &Controls) -> Entity {
    let row = commands
        .spawn_scene(bsn! {
            ChildOf(body)
            Node {column_gap:px(12)}
        })
        .id();
    let yes = controls.msg_quit_yes();
    // Feathers Activate also fires on Enter and Space. Only accept pointer clicks here.
    commands.spawn_scene(bsn! {
        ChildOf(row)
        @FeathersButton { @caption:bsn! { @label(yes) Pickable::IGNORE } }
        Node {min_width:px(110),min_height:px(36)}
        on(click_yes)
    });
    let no = controls.msg_quit_no();
    let cancel = Choice::Close;
    commands.spawn_scene(bsn! {
        ChildOf(row)
        @FeathersButton { @variant:ButtonVariant::Primary, @caption:bsn! { @label(no) Pickable::IGNORE } }
        Node {min_width:px(110),min_height:px(36)}
        cancel
        on(choose)
    }).id()
}

fn click_yes(event: On<PointerClick>, mut requests: MessageWriter<Choice>) {
    if event.button == PointerButton::Primary {
        requests.write(Choice::Quit);
    }
}

fn button(choice: Choice, caption: String) -> impl Scene {
    bsn! {
        @FeathersButton { @caption:bsn! { @label(caption) Pickable::IGNORE } }
        choice
        Node {min_width:px(158),min_height:px(36)}
        on(choose)
    }
}

fn choose(event: On<Activate>, choices: Query<&Choice>, mut requests: MessageWriter<Choice>) {
    if let Ok(choice) = choices.get(event.entity) {
        requests.write(*choice);
    }
}

// Keep modal ownership through input evaluation, even when Space closes help.
fn apply_choice(
    mut choices: MessageReader<Choice>,
    mut dialog: ResMut<Dialog>,
    mut change: ResMut<LanguageSwitch>,
    mut languages: ResMut<Languages>,
    mut exit: MessageWriter<AppExit>,
) {
    for choice in choices.read() {
        match choice {
            Choice::Close => *dialog = Dialog::Closed,
            Choice::Language(locale) if *dialog == Dialog::Languages => {
                change.request(*locale, &mut languages);
            }
            Choice::Quit if *dialog == Dialog::ConfirmQuit => {
                exit.write(AppExit::Success);
            }
            Choice::Quit | Choice::Language(_) => {}
        }
    }
}

pub(super) fn reference(
    c: &Controls,
    grid: bool,
    enabled: impl Fn(Control) -> bool,
) -> (String, String) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let entry = |key: &str, text: String| c.msg_shortcut_label(text, key);
    let describe = |id: Control| entry(&id.shortcut(), presentation::title(id, grid, c));
    left.push(c.msg_help_selection_playback_heading());
    left.push(describe(Control::Search));
    if !grid {
        left.extend([Control::PrevModel, Control::NextModel].map(describe));
    }
    left.extend(
        [
            Control::Previous,
            Control::Back,
            Control::Play,
            Control::Step,
            Control::Next,
            Control::Loop,
        ]
        .map(describe),
    );
    left.push(String::new());
    left.push(c.msg_display_heading());
    left.extend(
        [
            Control::Skeleton,
            Control::BindPose,
            Control::Colours,
            Control::Sync,
        ]
        .map(describe),
    );
    if enabled(Control::Rotation) {
        left.push(describe(Control::Rotation));
    }
    if enabled(Control::Diagnostics) {
        left.push(describe(Control::Diagnostics));
    }
    if !grid {
        if enabled(Control::Opacity) {
            left.push(describe(Control::Opacity));
        }
        left.push(describe(Control::Photo));
    }
    right.push(c.msg_camera_heading());
    right.push(entry(
        "RMB",
        if grid {
            c.msg_camera_mouse_look()
        } else {
            c.msg_camera_drag_orbit()
        },
    ));
    right.extend(
        [
            Control::Left,
            Control::Right,
            Control::Up,
            Control::Down,
            Control::Forward,
            Control::Backward,
        ]
        .map(describe),
    );
    right.push(describe(Control::Fast));
    let wheel = c.msg_camera_wheel_label();
    if grid {
        right.push(entry("M", c.msg_camera_capture_help()));
        right.push(entry(&wheel, c.msg_camera_wheel_speed()));
        right.push(entry("Num 1 / 3 / 7", c.msg_camera_snap_views()));
        right.push(entry("Ctrl", c.msg_camera_reverse_snap()));
    } else {
        right.push(entry(&wheel, c.msg_camera_wheel_zoom()));
    }
    right.push(String::new());
    right.push(c.msg_help_tools_heading());
    if enabled(Control::Settings) {
        right.push(describe(Control::Settings));
    }
    right.extend(
        [
            Control::Grid,
            Control::Fullscreen,
            Control::Hud,
            Control::Help,
        ]
        .map(describe),
    );
    right.push(entry("Tab / Shift+Tab", c.msg_focus_move()));
    right.push(entry("Enter / Space", c.msg_focus_activate()));
    right.push(entry("Esc", c.msg_dialog_escape_help()));
    (left.join("\n"), right.join("\n"))
}
