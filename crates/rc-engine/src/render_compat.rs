//! Native GLES shader compatibility, selected from the adapter actually in use.
//!
//! The GS interpolates RGBA and fog in screen space. GLSL ES has no portable
//! `noperspective` qualifier (Naga rejects WGSL `@interpolate(linear)` for ES).
//! `RERAC_GLES` uses ordinary perspective varyings containing `attribute * clip.w`;
//! the fragment multiplies by `@builtin(position).w` (the reciprocal clip w).
//! These cancel the perspective interpolation denominator, reproducing affine
//! interpolation without an extra varying or changing perspective-correct UVs.

use bevy::prelude::*;
use bevy::render::render_resource::RenderPipelineDescriptor;
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::render::{RenderPlugin, settings::{Gles3MinorVersion, RenderCreation, WgpuSettings}};
use std::sync::atomic::{AtomicBool, Ordering};

mod view_bindings;

// Material::specialize is a static function with no access to World. This
// executable has one render device, set in finish before any pipeline is queued.
static GLES: AtomicBool = AtomicBool::new(false);
static DATA_TEXTURES: AtomicBool = AtomicBool::new(false);

pub fn uses_data_textures() -> bool { DATA_TEXTURES.load(Ordering::Relaxed) }

/// Bevy 0.19 passes no display to wgpu 29, which gives EGL a surfaceless
/// context with no presentation modes. Explicit GL requests use winit's owned
/// display handle; the existing automatic/native-backend path stays unchanged.
pub struct NativeRenderPlugin;

impl Plugin for NativeRenderPlugin {
    fn build(&self, app: &mut App) {
        let settings = WgpuSettings { gles3_minor_version: Gles3MinorVersion::Version1, ..default() };
        // QA sweeps can render several cases at once. Keep GL pipeline creation on
        // the context owner so a slow startup cannot time out a background worker.
        let synchronous_pipeline_compilation = cfg!(feature = "qa")
            && settings.backends == Some(wgpu::Backends::GL)
            && std::env::var_os("RC_QA_TICKS").is_some();
        #[cfg(all(feature = "gles", not(target_arch = "wasm32")))]
        let creation = if settings.backends == Some(wgpu::Backends::GL) {
            create_gl_renderer(app, &settings)
        } else { RenderCreation::Automatic(Box::new(settings)) };
        #[cfg(any(not(feature = "gles"), target_arch = "wasm32"))]
        let creation = RenderCreation::Automatic(Box::new(settings));
        app.add_plugins(RenderPlugin { render_creation: creation, synchronous_pipeline_compilation, ..default() });
        // QA screenshots use GL buffer mapping and destruction, which need the same context.
        if synchronous_pipeline_compilation {
            if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
                render.insert_resource(bevy::render::view::screenshot::SynchronousScreenshotReadback);
            }
        }
    }
}

#[cfg(all(feature = "gles", not(target_arch = "wasm32")))]
fn create_gl_renderer(app: &App, settings: &WgpuSettings) -> RenderCreation {
    use bevy::render::renderer::{RenderAdapterInfo, RenderInstance, RenderQueue, WgpuWrapper};
    use bevy::render::settings::WgpuSettingsPriority;
    use std::sync::Arc;
    let mut descriptor = match app.world().get_resource::<bevy::winit::DisplayHandleWrapper>() {
        Some(display) => wgpu::InstanceDescriptor::new_with_display_handle(Box::new(display.0.clone())),
        None => wgpu::InstanceDescriptor::new_without_display_handle(),
    };
    descriptor.backends = wgpu::Backends::GL;
    descriptor.flags = settings.instance_flags;
    descriptor.memory_budget_thresholds = settings.instance_memory_budget_thresholds;
    descriptor.backend_options.gl.gles_minor_version = Gles3MinorVersion::Version1;
    let instance = wgpu::Instance::new(descriptor);
    // Preserve Bevy's user-facing adapter-selection overrides.
    let force_fallback_adapter = std::env::var("WGPU_FORCE_FALLBACK_ADAPTER")
        .map_or(settings.force_fallback_adapter, |v| !(v.is_empty() || v == "0" || v == "false"));
    let adapter_name = std::env::var("WGPU_ADAPTER_NAME").ok().or_else(|| settings.adapter_name.clone());
    let named = adapter_name.and_then(|name| {
        bevy::tasks::block_on(instance.enumerate_adapters(wgpu::Backends::GL)).into_iter()
            .find(|adapter| adapter.get_info().name.to_lowercase().contains(&name.to_lowercase()))
    });
    let adapter = named.unwrap_or_else(|| {
        bevy::tasks::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: settings.power_preference, force_fallback_adapter, compatible_surface: None,
        })).expect("GL renderer: no suitable adapter (OpenGL ES 3.1 or desktop OpenGL 4.3 required)")
    });
    let info = adapter.get_info();
    info!("{:?}", info);
    let mut limits = if matches!(settings.priority, WgpuSettingsPriority::Functionality) {
        adapter.limits()
    } else { settings.limits.clone() };
    if let Some(constrained) = &settings.constrained_limits {
        limits = limits.or_worse_values_from(constrained);
    }
    // The game uses no storage textures. Bevy eagerly compiles unused
    // environment-map generators at >=6; their read/write rgba16f images are
    // not portable GLSL ES. Keep compute/storage buffers fully available.
    limits.max_storage_textures_per_shader_stage = limits.max_storage_textures_per_shader_stage.min(4);
    let textures = limits.max_storage_buffers_per_shader_stage < 8
        || std::env::var("RC_GL_VERTEX_DATA_TEXTURES").as_deref() == Ok("1");
    if textures {
        assert!(limits.max_sampled_textures_per_shader_stage >= 8, "ReRAC2 needs eight sampled textures per stage for its GL texture data path");
        // Bevy supplies its uniform mesh and CPU preprocessing path at this limit.
        limits.max_storage_buffers_per_shader_stage = 0;
        limits.max_dynamic_storage_buffers_per_pipeline_layout = 0;
        limits.max_storage_textures_per_shader_stage = 0;
        limits.max_uniform_buffer_binding_size = limits.max_uniform_buffer_binding_size.min(16 * 1024);
        DATA_TEXTURES.store(true, Ordering::Relaxed);
    }
    let mut features = if matches!(settings.priority, WgpuSettingsPriority::Functionality) {
        adapter.features()
    } else { wgpu::Features::empty() };
    if matches!(settings.priority, WgpuSettingsPriority::Functionality) && info.device_type == wgpu::DeviceType::DiscreteGpu {
        features.remove(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS);
    }
    if let Some(disabled) = settings.disabled_features { features.remove(disabled); }
    features |= settings.features;
    if let Err(reason) = check_gl_requirements(&info.driver_info, limits.max_storage_buffers_per_shader_stage) {
        eprintln!("error: GL renderer cannot run ReRAC: {reason}");
        std::process::exit(2);
    }
    let (device, queue) = bevy::tasks::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: settings.device_label.as_deref(),
        required_features: features,
        required_limits: limits,
        // Match Bevy's renderer initialization policy (bevy_render 0.19).
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        memory_hints: settings.memory_hints.clone(),
        trace: wgpu::Trace::Off,
    })).expect("GL renderer: device creation failed");
    RenderCreation::manual(
        RenderDevice::from(device),
        RenderQueue(Arc::new(WgpuWrapper::new(queue))),
        RenderAdapterInfo(WgpuWrapper::new(info)),
        RenderAdapter(Arc::new(WgpuWrapper::new(adapter))),
        RenderInstance(Arc::new(WgpuWrapper::new(instance))),
    )
}

pub struct RenderCompatPlugin;

impl Plugin for RenderCompatPlugin {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        let Some(adapter) = app.world().get_resource::<RenderAdapter>() else { return };
        let adapter_info = adapter.get_info();
        let gl = adapter_info.backend == wgpu::Backend::Gl;
        GLES.store(gl, Ordering::Relaxed);
        if gl {
            let limits = app.world().resource::<RenderDevice>().limits();
            if let Err(reason) = check_gl_requirements(&adapter_info.driver_info, limits.max_storage_buffers_per_shader_stage) {
                eprintln!("error: GL renderer cannot run ReRAC: {reason}");
                std::process::exit(2);
            }
            let data = if uses_data_textures() { "integer textures" } else { "storage buffers" };
            info!("GL renderer: {}; {} storage buffers per shader stage; shader data uses {data}",
                adapter_info.driver_info, limits.max_storage_buffers_per_shader_stage);
            if uses_data_textures() && std::env::var("RC_DORMANT_MESHES").as_deref() == Ok("1") {
                crate::hidden_world::install(app);
            }
            if uses_data_textures() && std::env::var("RC_MESH_SLAB_SHARED").as_deref() != Ok("1") {
                app.sub_app_mut(bevy::render::RenderApp).world_mut()
                    .resource_mut::<bevy::render::mesh::allocator::MeshAllocatorSettings>().large_threshold = 0;
            }
            install_gl_fallback_images(app);
            view_bindings::install(app);
            // EGL owns one serialized GL context. Keep GPU preparation and the
            // nested camera graphs on its render thread instead of migrating
            // the context between worker systems; gameplay remains parallel.
            if std::env::var("RC_GL_SINGLE_THREAD").map_or(true, |v| v.trim() != "0") {
                use bevy::ecs::schedule::{ScheduleLabel, SingleThreadedExecutor};
                let world = app.sub_app_mut(bevy::render::RenderApp).world_mut();
                for label in [
                    bevy::render::Render.intern(),
                    bevy::render::renderer::RenderGraph.intern(),
                    bevy::core_pipeline::schedule::Core3d.intern(),
                    bevy::core_pipeline::schedule::Core2d.intern(),
                ] {
                    world.schedule_scope(label, |_world, schedule| {
                        schedule.set_executor(SingleThreadedExecutor::new());
                    });
                }
                info!("GL render schedules: single threaded (one EGL context)");
            }
        }
    }
}

/// wgpu's GL adapter reports GL_VERSION verbatim as driver_info. ES 3.2 alone
/// guarantees fewer vertex storage blocks than our materials need: six custom
/// bindings plus Bevy's mesh and visibility buffers require at least eight.
fn check_gl_requirements(version: &str, storage_buffers: u32) -> Result<(), String> {
    let (number, required) = if let Some(es) = version.strip_prefix("OpenGL ES ") {
        (es, (3, 1))
    } else { (version, (4, 3)) };
    let mut numbers = number.split('.');
    let major = numbers.next().and_then(|s| s.parse::<u32>().ok());
    let minor = numbers.next().and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|s| s.parse::<u32>().ok());
    if !matches!((major, minor), (Some(a), Some(b)) if (a, b) >= required) {
        return Err(format!("OpenGL ES 3.1 (or desktop OpenGL 4.3) is required; driver reports {version:?}"));
    }
    if !uses_data_textures() && storage_buffers < 8 {
        return Err(format!("at least 8 storage buffers per shader stage are required; adapter exposes {storage_buffers}"));
    }
    Ok(())
}

/// Both stages must agree on their varying interface. Call from materials whose
/// shaders contain screen-space linear attributes (colour, fog, and sky UV).
pub fn specialize(descriptor: &mut RenderPipelineDescriptor) {
    if cfg!(feature = "rg40xxh") {
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("RERAC_FIXED_TEXTURE_FILTER".into());
        }
    }
    if uses_data_textures() {
        descriptor.vertex.shader_defs.push("RERAC_VERTEX_DATA_TEXTURES".into());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("RERAC_VERTEX_DATA_TEXTURES".into());
        }
    }
    if GLES.load(Ordering::Relaxed) {
        descriptor.vertex.shader_defs.push("RERAC_GLES".into());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("RERAC_GLES".into());
        }
    }
}

pub fn is_gl() -> bool { GLES.load(Ordering::Relaxed) }

/// GL chooses the texture target before a view exists: one layer means D2,
/// and square arrays with a multiple of six layers become cube textures.
/// Append an unused layer when needed, preserving all original layer indices.
pub fn array_texture_layers(layers: u32) -> u32 {
    if is_gl() { gl_array_texture_layers(layers) } else { layers }
}

fn gl_array_texture_layers(layers: u32) -> u32 {
    let layers = layers.max(2);
    if layers.is_multiple_of(6) { layers + 1 } else { layers }
}

/// GL texture targets are chosen at allocation time. A single layer allocates
/// D2 rather than D2Array, and six layers allocate Cube rather than CubeArray.
/// Bevy's generic one-element array fallbacks need padding on this backend.
fn install_gl_fallback_images(app: &mut App) {
    use bevy::ecs::schedule::ScheduleCleanupPolicy;
    use bevy::render::{RenderApp, RenderStartup, init_gpu_resource};
    use bevy::render::texture::{DefaultImageSampler, FallbackImage, FallbackImageZero};
    let render = app.sub_app_mut(RenderApp);
    render.world_mut().schedule_scope(RenderStartup, |world, schedule| {
        schedule.remove_systems_in_set(
            init_gpu_resource::<FallbackImage>, world, ScheduleCleanupPolicy::RemoveSystemsOnly,
        ).expect("replace Bevy GL fallback images");
    });
    render.add_systems(RenderStartup, gl_fallback_images
        .after(init_gpu_resource::<DefaultImageSampler>)
        .before(init_gpu_resource::<FallbackImageZero>));
}

fn gl_fallback_images(
    mut commands: Commands,
    device: Res<RenderDevice>,
    queue: Res<bevy::render::renderer::RenderQueue>,
    sampler: Res<bevy::render::texture::DefaultImageSampler>,
) {
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDataOrder, TextureFormat, TextureUsages, TextureViewDescriptor, TextureViewDimension};
    use bevy::render::texture::{FallbackImage, GpuImage};
    let make = |dimension: TextureViewDimension| {
        let layers = match dimension {
            TextureViewDimension::Cube => 6,
            TextureViewDimension::CubeArray => 12,
            TextureViewDimension::D2Array => 2,
            _ => 1,
        };
        let mut image = Image::new_fill(
            Extent3d { width: 1, height: 1, depth_or_array_layers: layers },
            dimension.compatible_texture_dimension(), &[255; 4], TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        if image.texture_descriptor.dimension == bevy::render::render_resource::TextureDimension::D2 {
            image.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
        }
        let texture = device.create_texture_with_data(&queue, &image.texture_descriptor, TextureDataOrder::default(), image.data.as_ref().unwrap());
        let descriptor = TextureViewDescriptor { dimension: Some(dimension), array_layer_count: Some(layers), ..default() };
        let texture_view = texture.create_view(&descriptor);
        GpuImage {
            texture, texture_view, sampler: (**sampler).clone(),
            texture_descriptor: image.texture_descriptor,
            texture_view_descriptor: Some(descriptor), had_data: true,
        }
    };
    commands.insert_resource(FallbackImage {
        d1: make(TextureViewDimension::D1), d2: make(TextureViewDimension::D2),
        d2_array: make(TextureViewDimension::D2Array), cube: make(TextureViewDimension::Cube),
        cube_array: make(TextureViewDimension::CubeArray), d3: make(TextureViewDimension::D3),
    });
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;
    use naga::back::glsl;
    use naga_oil::compose::{Composer, NagaModuleDescriptor, ShaderDefValue};

    #[test]
    fn gl_particle_arrays_avoid_2d_and_cube_texture_targets() {
        // The six-face heuristic affects real particle packs (level 3 has 60,
        // level 13 has 42), as well as a one-texture pack's allocation.
        for original in [1, 2, 6, 41, 42, 48, 49, 60] {
            let allocated = super::gl_array_texture_layers(original);
            assert!(allocated >= original);
            assert!(allocated > 1 && !allocated.is_multiple_of(6));
            assert!(allocated <= original + 1);
        }
    }

    #[test]
    fn glsl_sample_index_preserves_wgsl_unsigned_type() {
        let module = naga::front::wgsl::parse_str(
            "@fragment fn fragment(@builtin(sample_index) sample: u32) -> @location(0) vec4<f32> { return vec4<f32>(f32(sample)); }"
        ).unwrap();
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all(),
        ).validate(&module).unwrap();
        let options = glsl::Options { version: glsl::Version::new_gles(310), ..Default::default() };
        let pipeline = glsl::PipelineOptions { shader_stage: naga::ShaderStage::Fragment, entry_point: "fragment".into(), multiview: None };
        let mut output = String::new();
        glsl::Writer::new(&mut output, &module, &info, &options, &pipeline, Default::default())
            .unwrap().write().unwrap();
        // gl_SampleID is signed in GLSL, while the WGSL builtin is unsigned.
        assert!(output.contains("uint(gl_SampleID)"), "{output}");
    }

    #[test]
    fn gl_fallback_schedule_can_be_replaced_before_gpu_startup() {
        use bevy::app::SubApp;
        use bevy::ecs::schedule::Schedules;
        use bevy::render::{RenderApp, RenderStartup, init_gpu_resource};
        use bevy::render::texture::{DefaultImageSampler, FallbackImage, FallbackImageZero};
        let mut app = App::new();
        let mut render = SubApp::new();
        render.add_schedule(Schedule::new(RenderStartup));
        // The same chain and ambiguity configuration as TexturePlugin. Schedule
        // initialization must keep Schedules in World while updating its graph.
        render.add_systems(RenderStartup, (
            init_gpu_resource::<DefaultImageSampler>, init_gpu_resource::<FallbackImage>,
            init_gpu_resource::<FallbackImageZero>,
        ).chain().ambiguous_with_all());
        app.insert_sub_app(RenderApp, render);
        super::install_gl_fallback_images(&mut app);
        let render = app.sub_app_mut(RenderApp);
        assert!(render.world().resource::<Schedules>().get(RenderStartup).is_some());
        render.world_mut().schedule_scope(RenderStartup, |world, schedule| {
            schedule.initialize(world).unwrap();
            assert!(world.contains_resource::<Schedules>());
        });
        // No GPU resources were created: the test edits the schedule only.
    }

    #[test]
    fn gl_requirements_use_actual_driver_version_and_limits() {
        for version in ["OpenGL ES 3.1 Mesa 25.3.6", "OpenGL ES 3.2 V@123", "4.3 (Core Profile) Mesa", "4.6.0 NVIDIA"] {
            assert!(super::check_gl_requirements(version, 8).is_ok(), "{version}");
            assert!(super::check_gl_requirements(version, 7).unwrap_err().contains("storage buffers"));
        }
        for version in ["OpenGL ES 3.0 Mesa", "OpenGL ES 2.0", "4.2 (Core Profile)", "unknown"] {
            assert!(super::check_gl_requirements(version, 16).unwrap_err().contains("OpenGL ES 3.1"));
        }
    }

    /// The rasterizer perspective-interpolates a varying v as
    /// sum(lambda * v / w) / sum(lambda / w), while fragment position.w is
    /// sum(lambda / w). Multiplying both sides cancels perspective correction.
    #[test]
    fn affine_reconstruction_with_unequal_depths() {
        for (weights, w, values) in [
            ([0.2, 0.3, 0.5], [0.125, 16.0, 200.0], [0.0, 127.0, 255.0]),
            ([1.0, 0.0, 0.0], [0.01, 2.0, 80.0], [255.0, 0.0, 128.0]),
            ([0.01, 0.98, 0.01], [0.01, 500.0, 4.0], [-2.0, 0.5, 4.0]),
        ] {
            let reciprocal_w: f64 = (0..3).map(|i| weights[i] / w[i]).sum();
            let expected: f64 = (0..3).map(|i| weights[i] * values[i]).sum();
            let smooth: f64 = (0..3).map(|i| weights[i] * (values[i] * w[i]) / w[i]).sum::<f64>() / reciprocal_w;
            assert!((smooth * reciprocal_w - expected).abs() < 1e-12);
        }
    }

    #[test]
    fn affine_reconstruction_at_a_homogeneous_clip_edge() {
        // The clipper interpolates encoded attributes in homogeneous space.
        // Its t is different from the edge's projected screen-space fraction.
        let (w0, w1, a0, a1, t): (f64, f64, f64, f64, f64) = (0.25, 20.0, 10.0, 230.0, 0.3);
        let clipped_w = w0 * (1.0 - t) + w1 * t;
        let clipped_encoded = a0 * w0 * (1.0 - t) + a1 * w1 * t;
        let screen_t = t * w1 / clipped_w;
        let affine = a0 * (1.0 - screen_t) + a1 * screen_t;
        assert!((clipped_encoded / clipped_w - affine).abs() < 1e-12_f64);
    }

    /// Check the real varying declarations and compatibility assignments of
    /// every affected shader. The rest of each shader imports Bevy's renderer;
    /// those complete pipelines are covered by the runtime capture procedure.
    #[test]
    fn all_affine_shader_interfaces_compile_as_glsl_es_310() {
        fn conditional(source: &str) -> &str {
            let (mut depth, mut end) = (0, 0);
            for line in source.split_inclusive('\n') {
                end += line.len();
                let directive = line.trim_start();
                if directive.starts_with("#if") { depth += 1; }
                if directive.starts_with("#endif") {
                    depth -= 1;
                    if depth == 0 { return &source[..end]; }
                }
            }
            panic!("unterminated shader conditional");
        }

        let shaders = [
            ("TfragVertexOutput", include_str!("../assets/shaders/tfrag.wgsl")),
            ("MobyVertexOutput", include_str!("../assets/shaders/moby.wgsl")),
            ("MetalVertexOutput", include_str!("../assets/shaders/moby_metal.wgsl")),
            ("TieVertexOutput", include_str!("../assets/shaders/tie.wgsl")),
            ("ShrubVertexOutput", include_str!("../assets/shaders/shrub.wgsl")),
            ("BillboardVertexOutput", include_str!("../assets/shaders/shrub_billboard.wgsl")),
            ("ParticleVertexOutput", include_str!("../assets/shaders/particle.wgsl")),
            ("FxVertexOutput", include_str!("../assets/shaders/fx_prim.wgsl")),
            ("SkyVertexOutput", include_str!("../assets/shaders/sky.wgsl")),
        ];
        for (name, source) in shaders {
            let declaration = source.split_once(&format!("struct {name} {{")).unwrap().1
                .split_once("\n}").unwrap().0;
            let (before_fragment, fragment) = source.split_once("@fragment").unwrap();
            let encode = conditional(&before_fragment[before_fragment.rfind("#ifdef RERAC_GLES").unwrap()..]);
            let decode = conditional(fragment.split_once("    var in = raw;").unwrap().1);
            let fixture = format!(
                "struct {name} {{{declaration}\n}}\n\
                 @vertex fn vertex() -> {name} {{\n\
                 var out: {name}; out.position = vec4<f32>(0.0, 0.0, 0.5, 2.0);\n\
                 {encode}\nreturn out;\n}}\n\
                 @fragment fn fragment(raw: {name}) -> @location(0) vec4<f32> {{\n\
                 var in = raw;{decode}\nreturn vec4<f32>(in.color.rgb, 1.0);\n}}"
            );
            let smooth = match name {
                "FxVertexOutput" => Some("FX_PERSPECTIVE"),
                "SkyVertexOutput" => Some("SKY_PERSPECTIVE"),
                _ => None,
            };
            for (gles, smooth) in [(false, None), (true, None)].into_iter()
                .chain(smooth.map(|flag| (true, Some(flag))))
            {
                let defs = gles.then_some("RERAC_GLES").into_iter().chain(smooth)
                    .map(|flag| (flag.into(), ShaderDefValue::Bool(true))).collect();
                let module = Composer::default().make_naga_module(NagaModuleDescriptor {
                    source: &fixture, file_path: name, shader_defs: defs, ..Default::default()
                }).unwrap_or_else(|err| panic!("{name}, GLES={gles}: {err:?}"));
                let info = naga::valid::Validator::new(
                    naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all(),
                ).validate(&module).unwrap();
                for (stage, entry_point) in [(naga::ShaderStage::Vertex, "vertex"), (naga::ShaderStage::Fragment, "fragment")] {
                    let options = glsl::Options {
                        version: if gles { glsl::Version::new_gles(310) } else { glsl::Version::Desktop(450) },
                        ..Default::default()
                    };
                    let pipeline = glsl::PipelineOptions { shader_stage: stage, entry_point: entry_point.into(), multiview: None };
                    let mut output = String::new();
                    glsl::Writer::new(&mut output, &module, &info, &options, &pipeline, Default::default())
                        .unwrap_or_else(|err| panic!("{name}, GLES={gles}, {stage:?}: {err:?}"))
                        .write().unwrap();
                    assert_eq!(output.contains("noperspective"), !gles, "{name}, {stage:?}");
                }
            }
        }
    }
}
