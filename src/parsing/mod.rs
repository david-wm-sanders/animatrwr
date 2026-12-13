//! Convert game XML into typed voxel and animation assets.
mod animation;
mod model;
mod xml;

pub use animation::parse_animation_asset;
pub use model::parse_voxel_model;
pub(crate) use model::parse_voxel_model_with_source;
pub use xml::*;

/// Read just the root name for discovery and loader dispatch. Skip the UTF-8 BOM,
/// declarations and comments without running the full asset deserializer.
pub(crate) fn xml_root_tag(xml: &str) -> Option<String> {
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
