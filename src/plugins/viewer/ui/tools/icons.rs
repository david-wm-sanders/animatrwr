//! Small RGBA sprites. Each variant is drawn once and shared by every scene.
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use bevy_voxel_anim::VoxelHollowing;

pub(super) const SIZE: u32 = 16;
type Pixel = [u8; 4];
const CLEAR: Pixel = [0; 4];
const INK: Pixel = [20, 25, 37, 255];
const LIGHT: Pixel = [220, 237, 255, 255];
const BLUE: Pixel = [97, 173, 255, 255];
const MINT: Pixel = [82, 230, 207, 255];
const GOLD: Pixel = [255, 206, 91, 255];
const CORAL: Pixel = [255, 117, 102, 255];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Icon {
    Bone,
    Rotation,
    Camera,
    Play,
    Pause,
    Replay,
    Solid,
    Faces,
    Neighbours,
    Left,
    Right,
    Search,
    Help,
    Hud,
    Fullscreen,
    Grid,
    Single,
    Skeleton,
    Bind,
    Sync,
    Loop,
    Prev,
    Next,
    Back,
    Step,
    PrevModel,
    NextModel,
    Capture,
    Fast,
    Plus,
    Minus,
    Language,
    Up,
    Down,
    ZoomIn,
    ZoomOut,
    Forward,
    Backward,
}

impl From<VoxelHollowing> for Icon {
    fn from(value: VoxelHollowing) -> Self {
        match value {
            VoxelHollowing::Disabled => Self::Solid,
            VoxelHollowing::Faces => Self::Faces,
            VoxelHollowing::Neighbours => Self::Neighbours,
        }
    }
}

#[derive(Resource)]
pub(super) struct Icons(Vec<Handle<Image>>);

impl Icons {
    pub fn new(images: &mut Assets<Image>) -> Self {
        let variants = [
            Icon::Bone,
            Icon::Rotation,
            Icon::Camera,
            Icon::Play,
            Icon::Pause,
            Icon::Replay,
            Icon::Solid,
            Icon::Faces,
            Icon::Neighbours,
            Icon::Left,
            Icon::Right,
            Icon::Search,
            Icon::Help,
            Icon::Hud,
            Icon::Fullscreen,
            Icon::Grid,
            Icon::Single,
            Icon::Skeleton,
            Icon::Bind,
            Icon::Sync,
            Icon::Loop,
            Icon::Prev,
            Icon::Next,
            Icon::Back,
            Icon::Step,
            Icon::PrevModel,
            Icon::NextModel,
            Icon::Capture,
            Icon::Fast,
            Icon::Plus,
            Icon::Minus,
            Icon::Language,
            Icon::Up,
            Icon::Down,
            Icon::ZoomIn,
            Icon::ZoomOut,
            Icon::Forward,
            Icon::Backward,
        ];
        Self(
            variants
                .into_iter()
                .map(|icon| images.add(icon.image()))
                .collect(),
        )
    }

    pub fn get(&self, icon: Icon) -> Handle<Image> {
        self.0[icon as usize].clone()
    }
}

impl Icon {
    fn image(self) -> Image {
        let pixels = (0..16)
            .flat_map(|y| (0..16).flat_map(move |x| self.pixel(x, y)))
            .collect();
        let mut image = Image::new(
            Extent3d {
                width: SIZE,
                height: SIZE,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        image.sampler = ImageSampler::nearest();
        image
    }

    fn pixel(self, x: i32, y: i32) -> Pixel {
        let radius = (x - 8).pow(2) + (y - 8).pow(2);
        match self {
            Self::Bone => bone(x, y),
            Self::Rotation
                if (5..=9).contains(&x) && (5..=9).contains(&y) && (x - y).abs() <= 1 =>
            {
                GOLD
            }
            Self::Rotation => sprite(x, y, 0x381c_2221_8142_3c00, MINT),
            Self::Play if (4..=13).contains(&x) && (2 * y - 15).abs() <= 17 - x => MINT,
            Self::Pause if (3..=12).contains(&y) && matches!(x,3..=6|9..=12) => GOLD,
            Self::Replay if (2..=7).contains(&x) && (2..=7).contains(&y) && y >= x => LIGHT,
            Self::Replay if (15..=40).contains(&radius) && (x >= 8 || y >= 8) => MINT,
            Self::Camera => match (x, y) {
                (11..=13, 4..=5) => CORAL,
                (5..=10, 2..=3) => LIGHT,
                (1..=14, 4..=12) => match radius {
                    0..=4 => BLUE,
                    5..=11 => INK,
                    12..=19 => LIGHT,
                    _ if y <= 5 => LIGHT,
                    _ => [113, 136, 169, 255],
                },
                _ => CLEAR,
            },
            Self::Left => arrow(x, y),
            Self::Right => arrow(15 - x, y),
            Self::Up => arrow(y, x),
            Self::Down => arrow(15 - y, x),
            Self::Forward => sprite(x, y, 0x183c_66c3_183c_66c3, BLUE),
            Self::Backward => sprite(x, y, 0xc366_3c18_c366_3c18, BLUE),
            Self::ZoomIn | Self::ZoomOut => {
                let r = (x - 6).pow(2) + (y - 6).pow(2);
                if (20..=34).contains(&r) || (x >= 10 && y >= 10 && (x - y).abs() <= 1) {
                    LIGHT
                } else if (y == 6 && (3..=9).contains(&x))
                    || (self == Self::ZoomIn && x == 6 && (3..=9).contains(&y))
                {
                    MINT
                } else {
                    CLEAR
                }
            }
            Self::Search => sprite(x, y, 0x3c42_8181_8142_3c06, BLUE),
            Self::Help => sprite(x, y, 0x3c66_460c_1800_1818, GOLD),
            Self::Hud => sprite(x, y, 0x003c_42a5_a542_3c00, LIGHT),
            Self::Fullscreen => sprite(x, y, 0xe781_8100_0081_81e7, BLUE),
            Self::Grid => sprite(x, y, 0xdbdb_00db_db00_dbdb, MINT),
            Self::Single => sprite(x, y, 0x183c_3c18_7eff_6666, MINT),
            Self::Skeleton => sprite(x, y, 0x1818_7e5a_1818_2442, LIGHT),
            Self::Bind => sprite(x, y, 0x1818_ff3c_1818_2424, GOLD),
            Self::Sync => sprite(x, y, 0xff81_81bd_8181_ff18, BLUE),
            Self::Loop => sprite(x, y, 0x043e_4581_01a2_7c20, MINT),
            Self::Prev => sprite(x, y, 0x0042_464e_5e4e_4642, BLUE),
            Self::Next => sprite(x, y, 0x0042_6272_7a72_6242, BLUE),
            Self::Back => sprite(x, y, 0x0046_4c58_7058_4c46, LIGHT),
            Self::Step => sprite(x, y, 0x0062_321a_0e1a_3262, LIGHT),
            Self::PrevModel => sprite(x, y, 0x0c1e_1e4c_fe7f_4f1b, CORAL),
            Self::NextModel => sprite(x, y, 0x3078_7832_7ffe_32d8, CORAL),
            Self::Capture => sprite(x, y, 0x80c0_e0f0_f8d8_2424, GOLD),
            Self::Fast => sprite(x, y, 0x0090_4824_1224_4890, GOLD),
            Self::Plus => sprite(x, y, 0x0018_187e_7e18_1800, MINT),
            Self::Minus => sprite(x, y, 0x0000_007e_7e00_0000, CORAL),
            Self::Language => sprite(x, y, 0x3c5a_99ff_995a_3c00, BLUE),
            Self::Solid | Self::Faces | Self::Neighbours => self.cube(x, y),
            _ => CLEAR,
        }
    }

    fn cube(self, x: i32, y: i32) -> Pixel {
        let side = (2 * x - 15).abs() / 2;
        let top = side / 2;
        let ridge = 6 - top;
        if side > 6 || y < top || y > 14 - top {
            return CLEAR;
        }
        if y <= ridge {
            return LIGHT;
        }
        let row = y - ridge;
        let hole = match self {
            Self::Faces => (1..=5).contains(&side) && (2..=6).contains(&row),
            Self::Neighbours => (2..=4).contains(&side) && (3..=5).contains(&row),
            _ => false,
        };
        if hole {
            INK
        } else if x < 8 {
            BLUE
        } else {
            MINT
        }
    }
}

fn arrow(x: i32, y: i32) -> Pixel {
    let d = (2 * y - 15).abs() / 2;
    if (2..=7).contains(&x) && d <= x - 2 || (7..=13).contains(&x) && d <= 1 {
        LIGHT
    } else {
        CLEAR
    }
}

fn bone(x: i32, y: i32) -> Pixel {
    let along = x - y;
    let cap = [(2, 10), (5, 13), (10, 2), (13, 5)]
        .iter()
        .any(|&(cx, cy)| (x - cx).pow(2) + (y - cy).pow(2) <= 5);
    if cap || (along.abs() <= 9 && (x + y - 15).abs() <= 2) {
        match along {
            ..=-5 => MINT,
            -4..=0 => BLUE,
            1..=4 => GOLD,
            _ => CORAL,
        }
    } else {
        CLEAR
    }
}

// Each byte encodes one row. Expand the silhouette onto the 16-pixel canvas.
fn sprite(x: i32, y: i32, mask: u64, colour: Pixel) -> Pixel {
    if mask & (1 << (63 - (y / 2) * 8 - x / 2)) == 0 {
        CLEAR
    } else if y < 4 {
        LIGHT
    } else {
        colour
    }
}
