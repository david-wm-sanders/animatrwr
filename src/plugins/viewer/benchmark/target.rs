//! Describe the actual viewer target and detect a stalled render schedule.
use super::super::{camera::ViewerCamera, i18n::Languages};
use bevy::{
    camera::RenderTarget,
    prelude::*,
    render::{
        Render, RenderApp, RenderSystems, camera::ExtractedCamera, renderer::RenderAdapterInfo,
        view::ViewTarget,
    },
    window::PrimaryWindow,
};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

/// A render-world heartbeat. This does not measure GPU completion or presentation.
#[derive(Default)]
pub(super) struct RenderProgress {
    frames: Arc<AtomicUsize>,
    previous: usize,
}

impl RenderProgress {
    pub fn register(app: &mut App) {
        let frames = app.world().resource::<super::Run>().render.frames.clone();
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render.add_systems(
                Render,
                (move |views: Query<(), (With<ExtractedCamera>, With<ViewTarget>)>| {
                    if !views.is_empty() {
                        frames.fetch_add(1, Ordering::Relaxed);
                    }
                })
                .in_set(RenderSystems::Cleanup),
            );
        }
    }

    pub fn advanced(&mut self) -> bool {
        let frames = self.frames.load(Ordering::Relaxed);
        let advanced = frames != self.previous;
        self.previous = frames;
        advanced
    }
}

#[derive(bevy::ecs::system::SystemParam)]
pub(super) struct Target<'w, 's> {
    camera:
        Query<'w, 's, (&'static Camera, &'static RenderTarget, &'static Msaa), With<ViewerCamera>>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    adapter: Option<Res<'w, RenderAdapterInfo>>,
    languages: Res<'w, Languages>,
}

impl Target<'_, '_> {
    #[expect(
        clippy::print_stdout,
        reason = "Benchmark metadata precedes the timing CSV"
    )]
    pub fn report(&self) -> Result<String, &'static str> {
        let adapter = self.adapter.as_ref().ok_or("no GPU adapter available")?;
        let (camera, target, msaa) = self
            .camera
            .single()
            .map_err(|_| "expected one viewer camera")?;
        let (kind, presentation) = match target {
            RenderTarget::Image(_) if self.window.is_empty() => ("image", "n/a".to_owned()),
            RenderTarget::Window(_) => {
                let window = self
                    .window
                    .single()
                    .map_err(|_| "missing benchmark window")?;
                ("window", format!("{:?}", window.present_mode))
            }
            _ => return Err("unexpected viewer render target"),
        };
        let (Some(physical), Some(logical), Some(scale)) = (
            camera.physical_viewport_size(),
            camera.logical_viewport_size(),
            camera.target_scaling_factor(),
        ) else {
            return Err("viewer camera has no viewport");
        };
        if !camera.is_active || physical.min_element() == 0 {
            return Err("inactive or empty viewer viewport");
        }
        let size = format!("{}x{}", physical.x, physical.y);
        println!(
            "LAB BENCH target={kind} physical={size} logical={}x{} scale={scale} msaa={} \
             backend={:?} adapter={:?} driver={:?} driver_info={:?} locale={} presentation={presentation}",
            logical.x,
            logical.y,
            msaa.samples(),
            adapter.backend,
            adapter.name,
            adapter.driver,
            adapter.driver_info,
            self.languages.locale()
        );
        Ok(format!("{size} | {presentation}"))
    }
}
