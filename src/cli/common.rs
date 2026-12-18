//! Discovery, character settings and value parsers shared by CLI commands.
use bevy_voxel_anim::{RotationMethod, TransportRange, TransportRangeError};
use clap::{
    Args,
    builder::{OsStringValueParser, TypedValueParser},
};
use clap_lex::OsStrExt;
use std::path::PathBuf;

#[derive(Debug, Args)]
#[group(skip)]
pub(super) struct Roots {
    /// Override the Running With Rifles installation directory.
    #[arg(long, value_name = "PATH", help_heading = "Discovery")]
    pub rwr_dir: Option<PathBuf>,

    /// Replace automatic Workshop roots (repeatable).
    #[arg(long, value_name = "PATH", help_heading = "Discovery")]
    pub workshop_dir: Vec<PathBuf>,

    /// Add a named package root (repeatable).
    #[arg(long, value_name = "ALIAS=PATH", help_heading = "Discovery",
        value_parser = OsStringValueParser::new().try_map(native_asset_root))]
    pub asset_root: Vec<(String, PathBuf)>,
}

#[derive(Debug, Args)]
pub(super) struct CharacterArgs {
    #[command(flatten)]
    pub graphics: super::graphics::GraphicsArgs,
    /// Model package. Defaults to game/vanilla.
    #[arg(short, long, value_name = "KEY", value_parser = name, help_heading = "Character source and rotation")]
    pub package: Option<String>,

    /// Override the animation library (requires --package).
    #[arg(long, value_name = "KEY", requires = "package", value_parser = name, help_heading = "Character source and rotation")]
    pub animations_from: Option<String>,

    /// Bone rotation method.
    #[arg(long, value_parser = rotation_method, help_heading = "Character source and rotation",
        value_name = "shortest-arc|local-transport|corrected-slerp", default_value = "local-transport")]
    pub rotation: RotationMethod,

    /// Transition angles in degrees from bind.
    #[arg(long, value_name = "LOW,HIGH", value_parser = transport_range, default_value = "150,175", help_heading = "Character source and rotation")]
    pub transport_range: TransportRange,
}

impl CharacterArgs {
    pub(super) fn into_settings(
        self,
        discovery: rwr_catalog::discovery::DiscoveryOptions,
    ) -> (
        rwr_catalog::integration::PackageRequest,
        bevy_voxel_anim::RotationSettings,
    ) {
        // None permits the embedded fallback. Even an explicit game/vanilla
        // must remain Some so a missing installation fails the request.
        let package = rwr_catalog::integration::PackageRequest {
            discovery,
            package: self.package,
            animations_from: self.animations_from,
        };
        let rotation = bevy_voxel_anim::RotationSettings {
            method: self.rotation,
            range: self.transport_range,
        };
        (package, rotation)
    }
}

pub(super) fn finite(input: &str) -> Result<f32, &'static str> {
    input
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or("expected a finite number")
}

pub(super) fn playback_time(input: &str) -> Result<f32, &'static str> {
    let value = finite(input)?;
    (value >= 0.)
        .then_some(value)
        .ok_or("time must be zero or greater")
}

pub(super) fn dimensions(input: &str) -> Result<(u32, u32), &'static str> {
    const ERROR: &str = "expected positive pixel dimensions, for example 1280x720";
    let (width, height) = input.split_once(['x', 'X']).ok_or(ERROR)?;
    let pixels = |s: &str| {
        s.parse::<u32>()
            .ok()
            .filter(|&n| n > 0 && !s.starts_with('+'))
            .ok_or(ERROR)
    };
    Ok((pixels(width)?, pixels(height)?))
}

fn native_asset_root(input: std::ffi::OsString) -> Result<(String, PathBuf), &'static str> {
    const ERROR: &str = "expected ALIAS=PATH, for example mods=D:/mods/media/packages";
    let (alias, path) = input.split_once("=").ok_or(ERROR)?;
    let alias = alias
        .to_str()
        .filter(|s| !s.trim().is_empty())
        .ok_or(ERROR)?;
    if path.is_empty() {
        return Err(ERROR);
    }
    Ok((alias.into(), path.into()))
}

pub(super) fn rotation_method(s: &str) -> Result<RotationMethod, &'static str> {
    match s {
        "shortest-arc" => Ok(RotationMethod::ShortestArc),
        "local-transport" => Ok(RotationMethod::LocalTransport),
        "corrected-slerp" => Ok(RotationMethod::CorrectedSlerp),
        _ => Err("choose shortest-arc, local-transport or corrected-slerp"),
    }
}

#[derive(Debug, thiserror::Error)]
pub(super) enum RangeError {
    #[error("expected LOW,HIGH in degrees, for example 150,175")]
    Format,
    #[error("expected LOW,HIGH in degrees, for example 150,175")]
    Number(#[from] std::num::ParseFloatError),
    #[error(transparent)]
    Bounds(#[from] TransportRangeError),
}

pub(super) fn transport_range(s: &str) -> Result<TransportRange, RangeError> {
    let (low, high) = s.split_once(',').ok_or(RangeError::Format)?;
    Ok(TransportRange::new(
        low.trim().parse()?,
        high.trim().parse()?,
    )?)
}

pub(super) fn name(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("provide a non-empty name".into());
    }
    Ok(value.to_owned())
}

pub(super) fn target(value: &str) -> Result<[f32; 3], String> {
    let mut coordinates = value.split(',');
    let mut result = [0.0_f32; 3];
    for axis in &mut result {
        *axis = coordinates
            .next()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .ok_or("expected three finite coordinates, for example --target 0,28,-5")?;
    }
    if coordinates.next().is_some() {
        return Err("expected exactly three coordinates".into());
    }
    Ok(result)
}
