//! Compute padded side planes from current camera transforms in Update.
//! Never reject on a stale projection, unsupported view or unknown target.
use bevy::{
    camera::{RenderTarget, visibility::RenderLayers},
    ecs::system::SystemParam,
    math::{Affine3A, Vec3A},
    prelude::*,
    window::{PrimaryWindow, WindowRef},
};

pub(super) struct Sphere {
    center: Vec3,
    radius: f32,
}

impl Sphere {
    pub(super) fn new(
        world: Affine3A,
        center: Vec3,
        radius: f32,
        previous: f32,
        width: f32,
    ) -> Option<Self> {
        // Largest absolute row sum of AᵀA bounds the squared stretch,
        // including shear from composing non-uniform scale with rotation.
        let basis = world.matrix3;
        let stretch = ((basis.transpose() * basis).abs() * Vec3A::ONE)
            .max_element()
            .sqrt();
        let center = world.transform_point3(center);
        let radius =
            radius.max(previous) * stretch + width * std::f32::consts::FRAC_1_SQRT_2 + 0.001;
        (center.is_finite()
            && previous.is_finite()
            && radius.is_finite()
            && basis.determinant().abs() > f32::EPSILON)
            .then_some(Self { center, radius })
    }
}

type CameraInput<'a> = (
    &'a Camera,
    &'a Transform,
    Option<&'a Projection>,
    &'a RenderTarget,
    Option<&'a RenderLayers>,
    Has<ChildOf>,
);

#[derive(SystemParam)]
pub(crate) struct Cameras<'w, 's> {
    views: Query<'w, 's, CameraInput<'static>, With<Camera3d>>,
    windows: Query<'w, 's, &'static Window>,
    primary: Query<'w, 's, Entity, With<PrimaryWindow>>,
    images: Option<Res<'w, Assets<Image>>>,
}

pub(super) struct View<'a> {
    layers: &'a RenderLayers,
    position: Vec3,
    planes: Option<[[Vec4; 5]; 2]>,
}

impl Cameras<'_, '_> {
    fn size(&self, target: &RenderTarget) -> Option<UVec2> {
        match target {
            RenderTarget::Window(reference) => {
                let id = match reference {
                    WindowRef::Primary => self.primary.single().ok()?,
                    WindowRef::Entity(id) => *id,
                };
                Some(self.windows.get(id).ok()?.physical_size())
            }
            RenderTarget::Image(image) => Some(self.images.as_ref()?.get(&image.handle)?.size()),
            RenderTarget::None { size } => Some(*size),
            RenderTarget::TextureView(_) => None,
        }
    }

    pub(super) fn current(&self, margins: [f32; 2]) -> Vec<View<'_>> {
        self.views
            .iter()
            .filter(|(camera, ..)| camera.is_active)
            .map(|(camera, transform, projection, target, layers, parent)| {
                let known = !parent
                    && camera.sub_camera_view.is_none()
                    && self
                        .size(target)
                        .is_some_and(|size| Some(size) == camera.physical_target_size());
                let planes = projection
                    .filter(|_| known)
                    .and_then(|projection| planes(camera, transform, projection, margins));
                View {
                    layers: layers.unwrap_or_default(),
                    position: transform.translation,
                    planes,
                }
            })
            .collect()
    }
}

fn planes(
    camera: &Camera,
    transform: &Transform,
    projection: &Projection,
    margins: [f32; 2],
) -> Option<[[Vec4; 5]; 2]> {
    let size = camera.physical_viewport_size()?;
    if size.min_element() == 0
        || transform.scale != Vec3::ONE
        || !transform.rotation.is_normalized()
        || !matches!(
            projection,
            Projection::Perspective(_) | Projection::Orthographic(_)
        )
    {
        return None;
    }
    // Bevy updates the aspect ratio and target in PostUpdate. On a resize
    // or projection change, wait until the computed matrix agrees again.
    let mut projection = projection.clone();
    let viewport = size.as_vec2();
    projection.update(viewport.x, viewport.y);
    let clip = projection.get_clip_from_view();
    if clip != camera.clip_from_view() {
        return None;
    }
    let matrix = clip * transform.to_matrix().inverse();
    let [x, y, z, w] = [0, 1, 2, 3].map(|i| matrix.row(i));
    // Standard contours reach four physical pixels. Include one more
    // pixel for edge samples. A margin is a fraction of EACH side's extent.
    let planes = margins.map(|margin| {
        let pad = Vec2::splat(1. + 2. * margin) + 10. / viewport;
        let (horizontal, vertical) = (w * pad.x, w * pad.y);
        // Reverse Z near plane. Omitting far only admits extra work.
        [
            horizontal + x,
            horizontal - x,
            vertical + y,
            vertical - y,
            w - z,
        ]
        .map(|p| p / p.truncate().length())
    });
    planes
        .iter()
        .flatten()
        .all(|p| p.is_finite())
        .then_some(planes)
}

// Exclude only if every matching active view has a separating plane.
// Return the nearest camera distance for the independent proximity policy.
pub(super) fn outside(
    views: &[View],
    layers: &RenderLayers,
    sphere: Sphere,
    deferred: bool,
) -> Option<f32> {
    let mut nearest = f32::INFINITY;
    for view in views.iter().filter(|v| v.layers.intersects(layers)) {
        let [entry, exit] = view.planes.as_ref()?;
        let planes = if deferred { entry } else { exit };
        if !planes
            .iter()
            .any(|p| p.dot(sphere.center.extend(1.)) < -sphere.radius)
        {
            return None;
        }
        nearest = nearest.min(view.position.distance(sphere.center));
    }
    nearest.is_finite().then_some(nearest)
}
