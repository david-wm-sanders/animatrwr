//! Convert game XML into typed voxel and animation assets.
mod animation;
mod model;

pub use animation::parse_animation_asset;
pub use model::parse_voxel_model;
pub(crate) use model::parse_voxel_model_with_source;
pub use rwr_data::xml::*;
pub(crate) use rwr_data::xml_root_tag;
