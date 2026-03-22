//! A simple glTF scene viewer.
//!
//! Usage: `scene_viewer /path/to/model.glb`

use argh::FromArgs;
use bevy::{
    asset::UnapprovedPathMode,
    camera::primitives::{Aabb, Sphere},
    camera_controller::free_camera::{FreeCamera, FreeCameraPlugin},
    core_pipeline::prepass::{DeferredPrepass, DepthPrepass},
    gltf::{convert_coordinates::GltfConvertCoordinates, Gltf, GltfPlugin},
    pbr::DefaultOpaqueRendererMethod,
    prelude::*,
    render::occlusion_culling::OcclusionCulling,
    scene::InstanceId,
};
use std::{f32::consts::*, fmt};

#[derive(FromArgs, Resource)]
/// A simple glTF scene viewer
struct Args {
    /// the path to the glTF scene
    #[argh(positional, default = "\".\".to_string()")]
    scene_path: String,
    /// enable a depth prepass
    #[argh(switch)]
    depth_prepass: Option<bool>,
    /// enable occlusion culling
    #[argh(switch)]
    occlusion_culling: Option<bool>,
    /// enable deferred shading
    #[argh(switch)]
    deferred: Option<bool>,
    /// spawn a light even if the scene already has one
    #[argh(switch)]
    add_light: Option<bool>,
    /// enable scene coordinate conversion
    #[argh(switch)]
    convert_scene_coordinates: Option<bool>,
    /// enable mesh coordinate conversion
    #[argh(switch)]
    convert_mesh_coordinates: Option<bool>,
}

impl Args {
    fn rotation(&self) -> Quat {
        if self.convert_scene_coordinates == Some(true) {
            Quat::from_xyzw(0.0, 1.0, 0.0, 0.0)
        } else {
            Quat::IDENTITY
        }
    }
}

#[derive(Resource)]
struct SceneHandle {
    gltf_handle: Handle<Gltf>,
    scene_index: usize,
    instance_id: Option<InstanceId>,
    is_loaded: bool,
    has_light: bool,
}

impl SceneHandle {
    fn new(gltf_handle: Handle<Gltf>, scene_index: usize) -> Self {
        Self {
            gltf_handle,
            scene_index,
            instance_id: None,
            is_loaded: false,
            has_light: false,
        }
    }
}

impl fmt::Display for SceneHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "
Scene Controls:
    L           - animate light direction
    U           - toggle shadows
    C           - cycle cameras
"
        )
    }
}

fn main() {
    let args: Args = argh::from_env();
    let deferred = args.deferred;

    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: format!("scene viewer - {}", std::path::Path::new(&args.scene_path).file_name().unwrap_or_default().to_string_lossy()),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                file_path: std::env::var("CARGO_MANIFEST_DIR")
                    .unwrap_or_else(|_| ".".to_string()),
                unapproved_path_mode: UnapprovedPathMode::Allow,
                ..default()
            })
            .set(GltfPlugin {
                convert_coordinates: GltfConvertCoordinates {
                    rotate_scene_entity: args.convert_scene_coordinates == Some(true),
                    rotate_meshes: args.convert_mesh_coordinates == Some(true),
                },
                ..default()
            }),
    )
    .add_plugins(FreeCameraPlugin)
    .insert_resource(args)
    .add_systems(Startup, setup)
    .add_systems(PreUpdate, scene_load_check)
    .add_systems(PreUpdate, setup_scene_after_load)
    .add_systems(Update, (update_lights, camera_tracker));

    if deferred == Some(true) {
        app.insert_resource(DefaultOpaqueRendererMethod::deferred());
    }

    app.init_resource::<CameraTracker>().run();
}

fn parse_scene(scene_path: String) -> (String, usize) {
    if scene_path.contains('#') {
        let gltf_and_scene = scene_path.split('#').collect::<Vec<_>>();
        if let Some((last, path)) = gltf_and_scene.split_last()
            && let Some(index) = last
                .strip_prefix("Scene")
                .and_then(|index| index.parse::<usize>().ok())
        {
            return (path.join("#"), index);
        }
    }
    (scene_path, 0)
}

fn setup(mut commands: Commands, asset_server: Res<AssetServer>, args: Res<Args>) {
    let scene_path = std::path::Path::new(&args.scene_path);
    let scene_path = if scene_path.is_relative() {
        std::env::current_dir()
            .unwrap()
            .join(scene_path)
            .to_string_lossy()
            .to_string()
    } else {
        args.scene_path.clone()
    };
    info!("Loading {}", scene_path);
    let (file_path, scene_index) = parse_scene(scene_path);
    commands.insert_resource(SceneHandle::new(asset_server.load(file_path), scene_index));
}

fn scene_load_check(
    asset_server: Res<AssetServer>,
    mut scenes: ResMut<Assets<Scene>>,
    gltf_assets: Res<Assets<Gltf>>,
    mut scene_handle: ResMut<SceneHandle>,
    mut scene_spawner: ResMut<SceneSpawner>,
) {
    match scene_handle.instance_id {
        None => {
            if asset_server
                .load_state(&scene_handle.gltf_handle)
                .is_loaded()
            {
                let gltf = gltf_assets.get(&scene_handle.gltf_handle).unwrap();
                if gltf.scenes.len() > 1 {
                    info!(
                        "Displaying scene {} out of {}",
                        scene_handle.scene_index,
                        gltf.scenes.len()
                    );
                }

                let gltf_scene_handle =
                    gltf.scenes
                        .get(scene_handle.scene_index)
                        .unwrap_or_else(|| {
                            panic!(
                                "glTF file doesn't contain scene {}!",
                                scene_handle.scene_index
                            )
                        });
                let mut scene = scenes.get_mut(gltf_scene_handle).unwrap();
                let mut query = scene
                    .world
                    .query::<(Option<&DirectionalLight>, Option<&PointLight>)>();
                scene_handle.has_light =
                    query
                        .iter(&scene.world)
                        .any(|(maybe_directional_light, maybe_point_light)| {
                            maybe_directional_light.is_some() || maybe_point_light.is_some()
                        });
                scene_handle.instance_id =
                    Some(scene_spawner.spawn(gltf_scene_handle.clone()));
                info!("Spawning scene...");
            }
        }
        Some(instance_id) if !scene_handle.is_loaded => {
            if scene_spawner.instance_is_ready(instance_id) {
                info!("...done!");
                scene_handle.is_loaded = true;
            }
        }
        Some(_) => {}
    }
}

fn setup_scene_after_load(
    mut commands: Commands,
    mut setup: Local<bool>,
    mut scene_handle: ResMut<SceneHandle>,
    args: Res<Args>,
    meshes: Query<(&GlobalTransform, Option<&Aabb>), With<Mesh3d>>,
) {
    if scene_handle.is_loaded && !*setup {
        *setup = true;
        if meshes.iter().any(|(_, maybe_aabb)| maybe_aabb.is_none()) {
            return;
        }

        let mut min = Vec3A::splat(f32::MAX);
        let mut max = Vec3A::splat(f32::MIN);
        for (transform, maybe_aabb) in &meshes {
            let aabb = maybe_aabb.unwrap();
            let sphere = Sphere {
                center: Vec3A::from(transform.transform_point(Vec3::from(aabb.center))),
                radius: transform.radius_vec3a(aabb.half_extents),
            };
            let aabb = Aabb::from(sphere);
            min = min.min(aabb.min());
            max = max.max(aabb.max());
        }

        let size = (max - min).length();
        let aabb = Aabb::from_min_max(Vec3::from(min), Vec3::from(max));

        info!("Spawning a controllable 3D perspective camera");
        let mut projection = PerspectiveProjection::default();
        projection.far = projection.far.max(size * 10.0);

        let walk_speed = size * 3.0;
        let camera_controller = FreeCamera {
            walk_speed,
            run_speed: 3.0 * walk_speed,
            ..default()
        };

        info!("{}", camera_controller);
        info!("{}", *scene_handle);

        let mut camera = commands.spawn((
            Camera3d::default(),
            Projection::from(projection),
            Transform::from_translation(
                Vec3::from(aabb.center)
                    + size * (args.rotation() * Vec3::new(0.5, 0.25, 0.5)),
            )
            .looking_at(Vec3::from(aabb.center), Vec3::Y),
            Camera {
                is_active: false,
                ..default()
            },
            camera_controller,
        ));

        if args.occlusion_culling == Some(true) {
            camera.insert((DepthPrepass, OcclusionCulling));
        }
        if args.depth_prepass == Some(true) {
            camera.insert(DepthPrepass);
        }
        if args.deferred == Some(true) {
            camera
                .insert(Msaa::Off)
                .insert(DepthPrepass)
                .insert(DeferredPrepass);
        }

        if !scene_handle.has_light || args.add_light == Some(true) {
            info!("Spawning a directional light");
            let mut light = commands.spawn((
                DirectionalLight::default(),
                Transform::from_translation(args.rotation() * Vec3::new(1.0, 1.0, 0.0))
                    .looking_at(Vec3::ZERO, Vec3::Y),
            ));
            if args.occlusion_culling == Some(true) {
                light.insert(OcclusionCulling);
            }
            scene_handle.has_light = true;
        }
    }
}

fn update_lights(
    key_input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut query: Query<(&mut Transform, &mut DirectionalLight)>,
    mut animate_directional_light: Local<bool>,
) {
    for (_, mut light) in &mut query {
        if key_input.just_pressed(KeyCode::KeyU) {
            light.shadow_maps_enabled = !light.shadow_maps_enabled;
        }
    }
    if key_input.just_pressed(KeyCode::KeyL) {
        *animate_directional_light = !*animate_directional_light;
    }
    if *animate_directional_light {
        for (mut transform, _) in &mut query {
            transform.rotation = Quat::from_euler(
                EulerRot::ZYX,
                0.0,
                time.elapsed_secs() * PI / 15.0,
                -FRAC_PI_4,
            );
        }
    }
}

#[derive(Resource, Default)]
struct CameraTracker {
    active_index: Option<usize>,
    cameras: Vec<Entity>,
}

impl CameraTracker {
    fn track_camera(&mut self, entity: Entity) -> bool {
        self.cameras.push(entity);
        if self.active_index.is_none() {
            self.active_index = Some(self.cameras.len() - 1);
            true
        } else {
            false
        }
    }

    fn active_camera(&self) -> Option<Entity> {
        self.active_index.map(|i| self.cameras[i])
    }

    fn set_next_active(&mut self) -> Option<Entity> {
        let active_index = self.active_index?;
        let new_i = (active_index + 1) % self.cameras.len();
        self.active_index = Some(new_i);
        Some(self.cameras[new_i])
    }
}

fn camera_tracker(
    mut camera_tracker: ResMut<CameraTracker>,
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut queries: ParamSet<(
        Query<(Entity, &mut Camera), (Added<Camera>, Without<FreeCamera>)>,
        Query<(Entity, &mut Camera), (Added<Camera>, With<FreeCamera>)>,
        Query<&mut Camera>,
    )>,
) {
    for (entity, mut camera) in queries.p0().iter_mut() {
        camera.is_active = camera_tracker.track_camera(entity);
    }
    for (entity, mut camera) in queries.p1().iter_mut() {
        camera.is_active = camera_tracker.track_camera(entity);
    }
    if keyboard_input.just_pressed(KeyCode::KeyC) {
        if let Some(e) = camera_tracker.active_camera()
            && let Ok(mut camera) = queries.p2().get_mut(e)
        {
            camera.is_active = false;
        }
        if let Some(e) = camera_tracker.set_next_active()
            && let Ok(mut camera) = queries.p2().get_mut(e)
        {
            camera.is_active = true;
        }
    }
}
