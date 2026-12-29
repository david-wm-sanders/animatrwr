use bevy::prelude::*;
use pause_host::{PausePlugin, PauseSet, Playback, TogglePause};

#[derive(Resource, Default)]
struct Observations(Vec<bool>);

fn observe(playback: Res<Playback>, mut seen: ResMut<Observations>) {
    seen.0.push(playback.paused());
}

#[test]
fn simultaneous_requests_pause_once_before_the_reader_runs() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, PausePlugin))
        .init_resource::<Observations>()
        .add_systems(Update, observe.after(PauseSet::Apply))
        .add_systems(
            Update,
            (|mut requests: MessageWriter<TogglePause>| {
                requests.write(TogglePause);
                requests.write(TogglePause);
            })
            .run_if(run_once)
            .before(PauseSet::Apply),
        );

    app.update();
    app.update();
    assert_eq!(app.world().resource::<Observations>().0, [true, true]);
}

#[test]
fn returning_reader_sees_current_state_without_replaying_old_requests() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, PausePlugin));
    app.world_mut().write_message(TogglePause);
    app.update();

    app.init_resource::<Observations>()
        .add_systems(Update, observe.after(PauseSet::Apply));
    app.update();
    app.world_mut().write_message(TogglePause);
    app.update();
    assert_eq!(app.world().resource::<Observations>().0, [true, false]);
}
