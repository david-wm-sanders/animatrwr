use super::Result;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use std::{io::Write, ops::Range};

pub(super) struct Layout {
    pub skeleton: Range<usize>,
    // Source order allows bindings to appear before the voxel table.
    records: Vec<Record>,
    definitions: usize,
}

struct Record {
    span: Range<usize>,
    index: usize,
    // Only a binding has an index attribute to rewrite.
    value: Option<Range<usize>>,
}

impl Layout {
    pub fn read(source: &str) -> Result<Self> {
        // quick-xml excludes the UTF-8 BOM from its reported byte positions.
        let xml = source.strip_prefix('\u{feff}').unwrap_or(source);
        let offset = source.len() - xml.len();
        let mut reader = Reader::from_str(xml);
        reader.config_mut().check_comments = true;
        let mut stack: Vec<String> = Vec::new();
        let mut seen_root = false;
        let mut skeleton_start = None;
        let mut skeleton = None;
        let mut records = Vec::new();
        let mut definitions = 0;
        loop {
            let start = offset + usize::try_from(reader.buffer_position())?;
            let event = reader.read_event()?;
            let empty = matches!(event, Event::Empty(_));
            let parent = stack.last().map_or("", String::as_str);
            match event {
                Event::Start(tag) | Event::Empty(tag) => {
                    let name = tag.name().0;
                    if stack.is_empty() {
                        if seen_root {
                            return Err("multiple XML roots".into());
                        }
                        seen_root = true;
                    }
                    check_tag(parent, &tag)?;
                    if name == "skeleton" && (skeleton_start.replace(start).is_some() || empty) {
                        return Err("expected one populated skeleton".into());
                    }
                    if name == "voxel" {
                        if !empty && !reader.read_text(tag.name())?.trim().is_empty() {
                            return Err("cannot safely rewrite nested voxel content".into());
                        }
                        let span = start..offset + usize::try_from(reader.buffer_position())?;
                        let (index, value) = if parent == "voxels" {
                            definitions += 1;
                            (definitions - 1, None)
                        } else {
                            let value = index_span(source, &span)?;
                            (source[value.clone()].parse()?, Some(value))
                        };
                        records.push(Record { span, index, value });
                    } else if !empty {
                        stack.push(name.to_owned());
                    }
                }
                Event::End(_) => {
                    if parent == "skeleton" {
                        skeleton = Some(
                            skeleton_start.ok_or("missing skeleton start")?
                                ..offset + usize::try_from(reader.buffer_position())?,
                        );
                    }
                    stack.pop();
                }
                Event::Eof if stack.is_empty() => break,
                Event::Decl(_) if start == offset => {}
                Event::Comment(_) => {}
                Event::Text(t) if parent == "notes" || t.trim().is_empty() => {}
                Event::Text(_) => return Err(format!(
                    "unexpected text in <{parent}> at byte {start}, cannot safely remap references"
                )
                .into()),
                Event::CData(_) | Event::GeneralRef(_) if parent == "notes" => {}
                _ => return Err(format!("unsupported XML content at byte {start}").into()),
            }
        }
        Ok(Self {
            skeleton: skeleton.ok_or("missing skeleton")?,
            records,
            definitions,
        })
    }

    pub fn rewrite(
        &self,
        source: &str,
        indices: &[Option<usize>],
        mut out: impl Write,
    ) -> Result<()> {
        if self.definitions != indices.len() {
            return Err("voxel count disagrees with parsed model".into());
        }
        let mut cursor = 0;
        for record in &self.records {
            let index = indices
                .get(record.index)
                .ok_or("binding outside voxel table")?;
            match (index, &record.value) {
                (None, _) => {
                    out.write_all(&source.as_bytes()[cursor..record.span.start])?;
                    cursor = record.span.end;
                }
                (Some(new), Some(value)) if *new != record.index => {
                    out.write_all(&source.as_bytes()[cursor..value.start])?;
                    write!(out, "{new}")?;
                    cursor = value.end;
                }
                _ => {}
            }
        }
        out.write_all(&source.as_bytes()[cursor..])?;
        Ok(())
    }
}

// A binding voxel has exactly one permitted attribute. Locate its original
// digits to retain single/double quotes and spacing around the equals sign.
fn index_span(source: &str, span: &Range<usize>) -> Result<Range<usize>> {
    let tag = &source[span.clone()];
    let quote = tag.find(['\'', '"']).ok_or("missing voxel index")?;
    let end = tag[quote + 1..]
        .find(['\'', '"'])
        .ok_or("unterminated voxel index")?;
    let start = span.start + quote + 1;
    Ok(start..start + end)
}

// Unknown references cannot be remapped reliably. Analysis can still inspect
// files outside this deliberately narrow export vocabulary.
fn check_tag(parent: &str, tag: &BytesStart<'_>) -> Result<()> {
    let name = tag.name().0;
    let allowed: &[&str] = match (parent, name) {
        ("", "model") => &["name", "author"],
        ("model", "voxels" | "skeleton" | "skeletonVoxelBindings" | "notes") => &[],
        ("voxels", "voxel") => &["x", "y", "z", "r", "g", "b", "a"],
        ("skeletonVoxelBindings", "group") => &["constraintIndex"],
        ("group", "voxel") => &["index"],
        ("skeleton", "particle") => &["id", "x", "y", "z", "name", "invMass", "bodyAreaHint"],
        ("skeleton", "stick") => &["a", "b"],
        _ => return Err(format!("unsupported <{name}> in <{parent}>").into()),
    };
    for attribute in tag.attributes() {
        let key = attribute?.key.0;
        if !allowed.contains(&key) {
            return Err(format!("unsupported attribute {key} on <{name}>").into());
        }
    }
    Ok(())
}
