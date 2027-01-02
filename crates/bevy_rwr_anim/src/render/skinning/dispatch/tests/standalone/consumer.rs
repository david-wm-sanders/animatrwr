//! A private consumer replaces the decoder import for one dispatch only.
use super::*;
use crate::render::test_support::{shader::compiled_kernel, supervised_device};
use bevy_animated_pointclouds::{
    CloudAppExt, CloudLayout, LayoutError, MatrixPose, PointCloud, PointFormat, Registry, Route,
    SKIN,
};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct QuarterPoint {
    xyz: [i8; 3],
    bone: u8,
    rgba: [u8; 4],
}
impl PointFormat for QuarterPoint {
    const DECODE_MODULE: &'static str = "consumer/quarter.wesl";
    const PROBE_SOURCE: Option<&'static str> = Some(include_str!("quarter.wesl"));
    fn metadata(&self) -> (Vec3, bool, u32) {
        (
            Vec3::from_array(self.xyz.map(f32::from)) * 0.25,
            self.rgba[3] == 255,
            u32::from(self.bone) + 1,
        )
    }
}

#[derive(TypePath)]
struct QuarterCloud<const N: usize>;
impl<const N: usize> CloudLayout for QuarterCloud<N> {
    type Point = QuarterPoint;
    type Pose = MatrixPose<N>;
    const SHADER: &'static str = SKIN;
}

const POINT: QuarterPoint = QuarterPoint {
    xyz: [-127, 67, -1],
    bone: 16,
    rgba: [10, 20, 30, 255],
};

fn register(app: &mut App) {
    app.try_register_cloud_layout::<QuarterCloud<17>>().unwrap();
}

fn source(app: &App, masked: bool) -> String {
    let registry = app.world().resource::<Registry>();
    let layout = registry.get::<QuarterCloud<17>>().unwrap();
    let descriptor = registry.descriptor(layout.id());
    assert_eq!(descriptor.decoder, QuarterPoint::DECODE_MODULE);
    assert_eq!(descriptor.skin.unwrap().0, SKIN);
    assert_eq!(
        descriptor.deformation,
        bevy_animated_pointclouds::registry::Descriptor::PACKED17.deformation
    );
    compile(
        SKIN_CENTRES,
        masked.then_some("MASKED_SKINNING"),
        descriptor.probe_source,
    )
    .unwrap()
}

#[test]
fn decoder_registration_is_isolated() {
    let mut app = App::new();
    register(&mut app);
    register(&mut app);
    assert!(matches!(
        app.try_register_cloud_layout::<QuarterCloud<32>>(),
        Err(LayoutError::Pair)
    ));
    let registry = app.world().resource::<Registry>();
    assert_eq!(registry.entries().count(), 1);
    for route in [Route::Vertex, Route::Compute, Route::Raster] {
        assert!(matches!(
            registry.for_route::<QuarterCloud<17>>(route),
            Err(LayoutError::UnsupportedRoute)
        ));
    }
    let cloud = PointCloud::<QuarterCloud<17>>::try_new(Box::new([POINT])).unwrap();
    assert_eq!(cloud.required_matrices(), 17);
    assert_eq!(
        Vec3::from(cloud.bounds().center),
        Vec3::new(-31.75, 16.75, -0.25)
    );
    assert!(cloud.opaque());
    for masked in [false, true] {
        let module = naga::front::wgsl::parse_str(&source(&app, masked)).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}

#[derive(Resource)]
struct Device(RenderResources);

#[test]
#[ignore = "supervised consumer decoder readback"]
fn consumer_decoder_readback() {
    supervised_device(
        |app, gpu| {
            register(app);
            app.insert_resource(Device(gpu));
        },
        |app| {
            let sources = [false, true].map(|masked| (masked, source(app, masked)));
            // Submit the two kernels inside a supervised frame so the driver
            // accounts for the readbacks before acknowledging completion.
            app.add_systems(Update, move |device: Res<Device>| {
                let gpu = &device.0;
                let mut pose = [Mat4::IDENTITY; MAX_BONES];
                pose[16] = Mat4::from_translation(Vec3::new(3., -4., 5.));
                for (masked, code) in &sources {
                    let masked = *masked;
                    let kernel = compiled_kernel(gpu, "skin_centres", code.clone());
                    check_kernel(
                        gpu,
                        &kernel,
                        masked,
                        bytemuck::bytes_of(&POINT),
                        &pose,
                        Vec4::new(-28.75, 12.75, 4.75, 1.),
                    );
                }
            });
            app.update();
        },
    );
}
