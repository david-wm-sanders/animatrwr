//! Keep preview reversible. Only an explicit speed edit can replace a launch override.
mod store;

use bevy::prelude::*;
use simulation::{Speed, SpeedPreview};
use std::path::PathBuf;
pub(super) use store::Problem;
use store::Store;

#[derive(Resource)]
pub(super) struct Settings {
    store: Option<Store>,
    rate: SpeedPreview,
    error: Option<Problem>,
}

impl Settings {
    pub fn startup() -> Self {
        let launch = std::env::var("CUBE_SPEED").ok().and_then(|raw| {
            let speed = raw.parse::<f64>().ok().and_then(Speed::new);
            if speed.is_none() {
                eprintln!("Ignoring invalid CUBE_SPEED {raw:?}");
            }
            speed
        });
        Self::load("./cube-settings.toml".into(), launch)
    }

    pub fn load(path: PathBuf, launch: Option<Speed>) -> Self {
        let default = store::default_speed();
        let (store, saved, error) = match Store::open(path) {
            Ok((store, saved)) => (Some(store), saved, None),
            Err(error) => {
                eprintln!("{error}");
                (None, None, Some(error))
            }
        };
        Self {
            store,
            rate: SpeedPreview::new(default, launch.or(saved)),
            error,
        }
    }

    pub fn speed(&self) -> Speed {
        self.rate.live()
    }

    pub fn preview(&mut self, speed: Speed) {
        self.rate.preview(speed);
    }

    pub fn reset(&mut self) {
        self.rate.reset();
    }

    pub fn cancel(&mut self) {
        self.rate.cancel();
        if self.store.is_some() {
            self.error = None;
        }
    }

    pub fn problem(&self) -> Option<&Problem> {
        self.error.as_ref()
    }

    pub fn apply(&mut self) -> bool {
        let Some(store) = &mut self.store else {
            return false;
        };
        if let Err(error) = self.rate.apply(|next| store.save(next)) {
            warn!("{error}");
            self.error = Some(error);
            return false;
        }
        self.error = None;
        true
    }
}

#[cfg(test)]
mod tests;
