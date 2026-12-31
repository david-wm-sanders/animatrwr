//! Edit only deliberately changed assignments. Use parsed byte spans so even
//! a document with mixed line endings keeps its other bytes intact.
use super::{
    CameraSpeed, DEFAULTS, GraphicsProfile, InterfaceSlider, OutlineSlider, PlaybackSlider,
    SettingsIssue, ViewerLanguage, ViewerPreferences, VoxelCameraFadeRange,
};
use std::ops::Range;
use toml_edit::{Document, Item};

/// An explicit edit. Setting a value equal to today's default pins it across upgrades.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Edit<T> {
    /// Preserve the original setting, including whether it was inherited.
    #[default]
    Keep,
    /// Override the shipped default.
    Set(T),
    /// Follow the shipped default again.
    Reset,
}

/// A pending save contains only deliberate edits. Do not initialise it from
/// the running window, active locale or effective graphics profile.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct SettingsEdits {
    /// Borderless fullscreen.
    pub fullscreen: Edit<bool>,
    /// Both dimensions form a single setting.
    pub window_size: Edit<[u32; 2]>,
    /// Renderer selection on the next launch.
    pub graphics: Edit<GraphicsProfile>,
    /// Display synchronisation.
    pub vsync: Edit<bool>,
    /// Individual motion rates indexed by [`CameraSpeed`].
    pub speeds: [Edit<f32>; CameraSpeed::ALL.len()],
    /// Reverse vertical pointer motion.
    pub invert_drag_y: Edit<bool>,
    /// Camera proximity effect.
    pub near_camera_fade: Edit<bool>,
    /// Both distances form one setting.
    pub fade_range: Edit<VoxelCameraFadeRange>,
    /// Set to None for an explicit system language preference.
    pub language: Edit<Option<ViewerLanguage>>,
    /// Panel opacity and popup durations.
    pub interface: [Edit<f32>; InterfaceSlider::ALL.len()],
    /// Frame and voxel statistics.
    pub show_statistics: Edit<bool>,
    /// Speed and cross-fade duration.
    pub playback: [Edit<f32>; PlaybackSlider::ALL.len()],
    /// Force looping at startup.
    pub looping: Edit<bool>,
    /// Pause at startup.
    pub start_paused: Edit<bool>,
    /// Last deliberate bone colour toggle.
    pub bone_colours: Edit<bool>,
    /// Last deliberate skeleton toggle.
    pub show_skeleton: Edit<bool>,
    /// Clear colour, or the precise original background.
    pub background: Edit<Option<[u8; 3]>>,
    /// Global outline visibility.
    pub outlines: Edit<bool>,
    /// Steady selection highlight for interactive views.
    pub selection_glow: Edit<super::SelectionGlow>,
    /// Distant and near glow radii, saved and reset as a pair.
    pub glow_range: Edit<super::GlowRange>,
    /// Default ink colour in sRGB bytes.
    pub ink: Edit<[u8; 3]>,
    /// Thickness and Standard limits, indexed by outline slider.
    pub widths: [Edit<f32>; OutlineSlider::ALL.len()],
}

impl SettingsEdits {
    /// Reset every known preference. Unknown keys and sections remain untouched.
    pub fn reset_all() -> Self {
        Self {
            language: Edit::Reset,
            bone_colours: Edit::Reset,
            show_skeleton: Edit::Reset,
            ..Self::reset_tabs()
        }
    }

    pub(crate) fn reset_tabs() -> Self {
        let mut edits = Self::default();
        edits.reset_display();
        edits.reset_camera();
        edits.reset_interface();
        edits.reset_playback();
        edits.reset_appearance();
        edits
    }

    /// Reset only the Playback tab.
    pub fn reset_playback(&mut self) {
        self.playback.fill(Edit::Reset);
        self.looping = Edit::Reset;
        self.start_paused = Edit::Reset;
    }

    /// Restore the whole Appearance tab, including inactive Standard limits.
    pub fn reset_appearance(&mut self) {
        self.background = Edit::Reset;
        self.outlines = Edit::Reset;
        self.selection_glow = Edit::Reset;
        self.glow_range = Edit::Reset;
        self.ink = Edit::Reset;
        self.widths.fill(Edit::Reset);
    }

    /// Reset the interface tab while preserving the globe choice.
    pub fn reset_interface(&mut self) {
        self.interface.fill(Edit::Reset);
        self.show_statistics = Edit::Reset;
    }

    /// Follow the shipped window and graphics settings again.
    pub fn reset_display(&mut self) {
        self.vsync = Edit::Reset;
        self.fullscreen = Edit::Reset;
        self.window_size = Edit::Reset;
        self.graphics = Edit::Reset;
    }

    /// Reset the camera section while keeping other pending edits.
    pub fn reset_camera(&mut self) {
        self.speeds.fill(Edit::Reset);
        self.invert_drag_y = Edit::Reset;
        self.near_camera_fade = Edit::Reset;
        self.fade_range = Edit::Reset;
    }

    fn assignments(
        self,
        saved: ViewerPreferences,
    ) -> impl Iterator<Item = (&'static str, &'static str, Edit<Literal>)> {
        let fields = [
            ("playback", "looping", self.looping.map(Literal::Toggle)),
            (
                "playback",
                "start_paused",
                self.start_paused.map(Literal::Toggle),
            ),
            (
                "appearance",
                "background_colour",
                self.background
                    .map(|v| Literal::Quoted(v.map_or_else(|| "default".to_owned(), super::hex))),
            ),
            ("outlines", "enabled", self.outlines.map(Literal::Toggle)),
            (
                "outlines",
                "glow_range",
                self.glow_range.map(|range| Literal::Range {
                    old: saved.appearance.glow_range.radii(),
                    new: range.radii(),
                }),
            ),
            (
                "outlines",
                "selection_glow",
                self.selection_glow
                    .map(|v| Literal::Quoted(v.key().to_owned())),
            ),
            (
                "outlines",
                "colour",
                self.ink.map(|v| Literal::Quoted(super::hex(v))),
            ),
            (
                "interface",
                "show_statistics",
                self.show_statistics.map(Literal::Toggle),
            ),
            (
                "viewer",
                "bone_colours",
                self.bone_colours.map(Literal::Toggle),
            ),
            (
                "viewer",
                "show_skeleton",
                self.show_skeleton.map(Literal::Toggle),
            ),
            ("display", "vsync", self.vsync.map(Literal::Toggle)),
            (
                "display",
                "fullscreen",
                self.fullscreen.map(Literal::Toggle),
            ),
            (
                "display",
                "window_size",
                self.window_size.map(Literal::Size),
            ),
            (
                "display",
                "graphics",
                self.graphics
                    .map(|profile| Literal::Quoted(profile.key().to_owned())),
            ),
            (
                "camera",
                "invert_drag_y",
                self.invert_drag_y.map(Literal::Toggle),
            ),
            (
                "camera",
                "near_camera_fade",
                self.near_camera_fade.map(Literal::Toggle),
            ),
            (
                "camera",
                "fade_range",
                self.fade_range.map(|r| Literal::Range {
                    old: saved.fade_range.distances(),
                    new: r.distances(),
                }),
            ),
            (
                "interface",
                "language",
                self.language.map(|lang| {
                    Literal::Quoted(lang.map_or_else(|| "system".to_owned(), ViewerLanguage::tag))
                }),
            ),
        ];
        fields.into_iter().chain(self.slider_assignments())
    }

    fn slider_assignments(
        self,
    ) -> impl Iterator<Item = (&'static str, &'static str, Edit<Literal>)> {
        let rates = CameraSpeed::ALL.map(|speed| {
            (
                "camera",
                speed.key(),
                self.speeds[speed as usize].map(Literal::Number),
            )
        });
        let interface = InterfaceSlider::ALL.map(|slider| {
            (
                "interface",
                slider.key(),
                self.interface[slider as usize].map(Literal::Number),
            )
        });
        let playback = PlaybackSlider::ALL.map(|slider| {
            (
                "playback",
                slider.key(),
                self.playback[slider as usize].map(Literal::Number),
            )
        });
        let widths = OutlineSlider::ALL.map(|slider| {
            (
                slider.section(),
                slider.key(),
                self.widths[slider as usize].map(Literal::Number),
            )
        });
        rates
            .into_iter()
            .chain(interface)
            .chain(playback)
            .chain(widths)
    }

    pub(super) fn render(
        self,
        original: Option<&str>,
        saved: ViewerPreferences,
    ) -> Result<Option<String>, SettingsIssue> {
        if original.is_none()
            && !self
                .assignments(saved)
                .any(|(_, _, edit)| matches!(edit, Edit::Set(_)))
        {
            return Ok(None);
        }
        let mut text = original.unwrap_or(DEFAULTS).to_owned();
        for (section, key, edit) in self.assignments(saved) {
            if original.is_some() && matches!(edit, Edit::Keep) {
                continue;
            }
            // Reparse after each splice so later spans refer to the edited bytes.
            let doc = Document::parse(text.clone())
                .map_err(|e| SettingsIssue::EditSyntax(Box::new(e)))?;
            let mut parent = Some(doc.as_item());
            let mut inline = false;
            for part in section.split('.') {
                parent = parent.and_then(|item| item.get(part));
                inline |= parent.is_some_and(Item::is_inline_table);
            }
            let table = parent.and_then(Item::as_table_like);
            let entry = table.and_then(|t| t.get_key_value(key));
            let layout = SettingsIssue::Layout { section, key };
            match (entry, edit) {
                (Some((_, value)), Edit::Set(new)) => {
                    replace(&mut text, value, &new, saved)?;
                }
                (None, Edit::Set(new)) => {
                    if inline {
                        return Err(layout);
                    }
                    let header = table_start(parent, layout)?;
                    insert(&mut text, header, section, key, &new.encode());
                }
                (Some((name, value)), _) => {
                    let start = name.span().ok_or(SettingsIssue::MissingSpan)?.start;
                    if original.is_none() {
                        text.insert_str(start, "# ");
                    } else {
                        // A dotted key occupies its own line too. Inline tables
                        // can share that line with unrelated settings.
                        if inline {
                            return Err(layout);
                        }
                        parent.and_then(Item::as_table).ok_or(layout)?;
                        remove(&mut text, start, span(value)?);
                    }
                }
                (None, _) => {}
            }
        }
        if original.is_none() {
            let eol = newline(&text);
            text.insert_str(0, &format!(
                "# Commented settings show defaults at creation time.{eol}# Uncomment to override, or comment out a value to follow future defaults.{eol}"
            ));
        }
        Ok((Some(text.as_str()) != original).then_some(text))
    }
}

impl<T> Edit<T> {
    fn map<U>(self, f: impl FnOnce(T) -> U) -> Edit<U> {
        match self {
            Self::Keep => Edit::Keep,
            Self::Reset => Edit::Reset,
            Self::Set(value) => Edit::Set(f(value)),
        }
    }
}

fn newline(text: &str) -> &'static str {
    if text
        .split_once('\n')
        .is_some_and(|(line, _)| line.ends_with('\r'))
    {
        "\r\n"
    } else {
        "\n"
    }
}

fn span(value: &Item) -> Result<Range<usize>, SettingsIssue> {
    value.span().ok_or(SettingsIssue::MissingSpan)
}

enum Literal {
    Toggle(bool),
    Number(f32),
    Quoted(String),
    Size([u32; 2]),
    Range { old: [f32; 2], new: [f32; 2] },
}

impl Literal {
    fn encode(&self) -> String {
        match self {
            Self::Toggle(v) => v.to_string(),
            Self::Number(v) => v.to_string(),
            Self::Quoted(tag) => format!("\"{tag}\""),
            Self::Size(pair) => format!("{pair:?}"),
            Self::Range { new, .. } => format!("{new:?}"),
        }
    }
}

fn replace(
    text: &mut String,
    value: &Item,
    new: &Literal,
    saved: ViewerPreferences,
) -> Result<(), SettingsIssue> {
    // Work backwards so numeric pairs retain comments and unchanged literals.
    for i in [1, 0] {
        let replacement = match new {
            Literal::Range { old, new } if old[i].to_bits() != new[i].to_bits() => {
                format!("{:?}", new[i])
            }
            Literal::Size(pair) if saved.window_size[i] != pair[i] => pair[i].to_string(),
            Literal::Range { .. } | Literal::Size(_) => continue,
            _ => {
                text.replace_range(span(value)?, &new.encode());
                return Ok(());
            }
        };
        let range = value
            .as_array()
            .and_then(|a| a.get(i))
            .and_then(toml_edit::Value::span)
            .ok_or(SettingsIssue::MissingSpan)?;
        text.replace_range(range, &replacement);
    }
    Ok(())
}

fn table_start(item: Option<&Item>, layout: SettingsIssue) -> Result<Option<usize>, SettingsIssue> {
    let Some(item) = item else { return Ok(None) };
    let table = item.as_table().filter(|t| !t.is_dotted()).ok_or(layout)?;
    // [outlines.standard] can precede an explicit [outlines] parent.
    if table.is_implicit() {
        return Ok(None);
    }
    Ok(Some(table.span().ok_or(SettingsIssue::MissingSpan)?.start))
}

fn insert(text: &mut String, header: Option<usize>, section: &str, key: &str, new: &str) {
    let eol = newline(text);
    let at = header.map_or(text.len(), |start| line_end(text, start));
    let separator = if at > 0 && !text[..at].ends_with('\n') {
        eol
    } else {
        ""
    };
    let heading = if header.is_none() {
        format!("[{section}]{eol}")
    } else {
        String::new()
    };
    text.insert_str(at, &format!("{separator}{heading}{key} = {new}{eol}"));
}

fn line_end(text: &str, from: usize) -> usize {
    text[from..].find('\n').map_or(text.len(), |n| from + n + 1)
}

fn remove(text: &mut String, key: usize, value: Range<usize>) {
    let start = text[..key].rfind('\n').map_or(0, |i| i + 1);
    let end = line_end(text, value.end);
    let mut notes = String::new();
    // Only numeric pairs may contain comments inside a value. Never
    // interpret a '#' inside a quoted string as a note.
    let from = if text[value.clone()].starts_with('[') {
        value.start
    } else {
        value.end
    };
    for line in text[from..end].split_inclusive('\n') {
        if let Some(pos) = line.find('#') {
            notes.push_str(&line[pos..]);
        }
    }
    text.replace_range(start..end, &notes);
}
