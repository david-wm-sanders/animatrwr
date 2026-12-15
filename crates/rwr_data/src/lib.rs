//! Engine-independent RWR model and animation data.
//! Inspect authored records via [xml] before consuming them with
//! [`xml::ModelXml::validate`] or [`xml::AnimationsXml::validate`]. The validated
//! model keeps unbound voxels, repeated assignments and every stick. Validation
//! resolves particle IDs and checks references without imposing a renderer limit.
//! Animation validation checks finite timing and a common, nonzero frame size.
//!
//! ```
//! use rwr_data::{AnimationSet, Error, Model};
//!
//! fn compatible(model: &str, clips: &str) -> Result<bool, Error> {
//!     AnimationSet::from_xml(clips)?.compatible_with(&Model::from_xml(model)?)
//! }
//! ```
#![warn(missing_docs)]
mod animation;
mod error;
mod model;
pub mod xml;

pub use animation::{AnimationSet, Clip, Frame, required_particles};
pub use error::Error;
pub use model::{Diagnostics, Model};

fn decode<T: serde::de::DeserializeOwned>(text: &str, expected: &'static str) -> Result<T, Error> {
    let root = xml_root_tag(text);
    if root.as_deref() != Some(expected) {
        return Err(Error::Root {
            expected,
            found: root,
        });
    }
    quick_xml::de::from_str(text).map_err(Error::Xml)
}

/// Read just the root name for discovery and loader dispatch. Skip the UTF-8 BOM,
/// declarations and comments without running the full asset deserializer.
pub fn xml_root_tag(xml: &str) -> Option<String> {
    use quick_xml::{Reader, events::Event};
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event().ok()? {
            Event::Start(tag) | Event::Empty(tag) => {
                return Some(tag.name().as_ref().to_owned());
            }
            Event::Eof => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::xml_root_tag;
    #[test]
    fn identifies_roots_after_xml_preambles() {
        assert_eq!(
            xml_root_tag(
                "\u{feff}<?xml version=\"1.0\"?>\n<!-- <ignored> -->\n<model name=\"test\">"
            )
            .as_deref(),
            Some("model")
        );
        assert_eq!(xml_root_tag("<animations>").as_deref(), Some("animations"));
        assert_eq!(xml_root_tag(""), None);
    }
}
