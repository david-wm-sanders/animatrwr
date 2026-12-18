//! Errors specific to the optional Bevy integration.
use crate::{DiscoveryError, SelectionError};
use bevy::asset::AssetLoadError;
use bevy_rwr_assets::VoxelModelError;
use std::{io, sync::Arc};
use thiserror::Error;

/// One rejected model. The surrounding report or request supplies its path.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum ModelError {
    #[error("{0}")]
    Location(#[from] DiscoveryError),
    #[error("{0}")]
    Read(#[from] io::Error),
    #[error("{0}")]
    Invalid(#[from] VoxelModelError),
    /// Bevy retains the asset path and the original reader or loader error.
    #[error("{0}")]
    LoadFailed(#[from] Arc<AssetLoadError>),
    /// No asset or recorded loader failure was available for this handle.
    #[error("model asset unavailable")]
    Unavailable,
    #[error("expected model XML, found animations")]
    WrongType,
    #[error("no renderable voxels")]
    NoPoints,
    #[error("{actual} particles, animations require {required}")]
    Incompatible { actual: usize, required: usize },
}

/// A failed selection or shared library prevents catalogue publication.
/// Individual model failures are retained separately in [`super::CatalogLoading`].
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum CatalogLoadError {
    #[error("{0}")]
    Selection(#[from] SelectionError),
    #[error("No RWR model candidates were discovered")]
    NoCandidates,
    #[error("Missing soldier_animations.xml")]
    MissingAnimations,
    #[error("{0}")]
    LoadFailed(#[from] Arc<AssetLoadError>),
    #[error("RWR soldier_animations.xml contains a model root")]
    WrongAnimationType,
    #[error("RWR soldier animation asset failed to load")]
    AnimationsUnavailable,
    #[error("Shared animations unavailable")]
    SharedAnimationsUnavailable,
    #[error("Invalid soldier_animations.xml: {0}")]
    InvalidAnimations(#[from] rwr_data::Error),
    #[error("No RWR models are compatible with soldier_animations.xml")]
    NoCompatibleModels,
}
