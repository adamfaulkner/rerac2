"""Pinned Westonpack X11/EGL client environment; no shell wrapper execution."""

import json
import os
from pathlib import Path
import re

import namespaces
import weston

DATASETS = Path('/mnt/sdcard/rerac/gamedata/datasets')
MUOS_PROFILE = 'rg40xx-h/muos-2601.0'
# Distilled from the pinned muOS controller row and observed evdev capabilities.
# SDL lists keyboard keys before BTN_*; gilrs-core 0.6.8 lists BTN_* first.
# The firmware row also contains volume keys that gilrs 0.11.2 cannot parse.
# Use gilrs indices here, retaining all game controls and the firmware's GUID.
# Provenance and the independent Linux-code checks live in handheld.md/tests.
MUOS_GILRS_MAPPING = (
    '19000000010000000100000000010000,muOS-Keys,'
    # Match PlayStation face-button positions on the RG40XX H: physical B is
    # Cross, A is Circle, X is Triangle and Y is Square.
    'a:b1,b:b0,x:b2,y:b3,leftshoulder:b4,rightshoulder:b5,'
    'lefttrigger:b10,righttrigger:b11,guide:b8,start:b7,back:b6,'
    'dpup:h0.1,dpleft:h0.8,dpright:h0.2,dpdown:h0.4,'
    'leftx:a0,lefty:a1,leftstick:b9,rightx:a2,righty:a3,rightstick:b12,platform:Linux,'
)


def platform_environment(profile):
    """Explicit board inputs and stock audio route; no inherited overrides."""
    if profile is None:
        return {}
    if profile != MUOS_PROFILE:
        raise ValueError('Unsupported platform profile')
    # muOS already owns the sound device through PipeWire. Our private XDG
    # runtime is for the owned display, so discover its stock pathname socket
    # explicitly. /run preserves borrowed OS entries in the worker's mount view.
    return {'SDL_GAMECONTROLLERCONFIG': MUOS_GILRS_MAPPING,
            'PIPEWIRE_RUNTIME_DIR': '/run'}


def validate_planet_policy(policy):
    if (not isinstance(policy, dict) or set(policy) != {'schema', 'lod1', 'terrain_u16', 'prop_u16'}
            or type(policy['schema']) is not int or policy['schema'] != 1
            or any(type(policy[name]) is not int or not 0 <= policy[name] <= 0x7ffff
                   for name in ('lod1', 'terrain_u16', 'prop_u16'))
            or policy['terrain_u16'] & ~policy['lod1']):
        raise ValueError('Invalid versioned planet performance policy')
    return dict(policy)


def validate_performance(value):
    if isinstance(value, dict) and 'planet_policy' in value:
        validate_planet_policy(value['planet_policy'])
        if value.get('tie_cap_planets') is not True:
            raise ValueError('Planet policy requires the planet performance preset')
    required = {'seconds', 'height', 'aa', 'shadows', 'threads'}
    if (not isinstance(value, dict) or not required <= set(value)
            or set(value) - required - {'cpu_diagnostics', 'disable_water', 'disable_moby_metal', 'disable_actor_arrays', 'direct_present', 'whole_system_timings', 'minimal_detail', 'terrain_lod1', 'terrain_u16', 'omit_shrubs', 'omit_ties', 'suppress_tie_raster', 'suppress_tie_vertices', 'position_only_tie', 'clip_tie_depth', 'fixed_tie_mip', 'approx_tie_fog', 'omit_sea', 'simple_sea', 'no_light', 'reuse_mesh_vertices', 'reuse_mesh_indices', 'reduce_distant_sparks', 'reduce_kalebo_traffic', 'fast_effects', 'spatial_moby_palette', 'disable_gizmos', 'trim_postprocess', 'skip_hidden_hero_palette', 'large_retained_fx', 'sky_batch', 'audio', 'audio_linear', 'audio_profile', 'audio_async', 'audio_async_profile', 'dense_dynamic_palette', 'dense_dynamic_palette_auto', 'dense_dynamic_palette_variable', 'dense_dynamic_palette_variable_auto', 'extract_profile', 'extract_single_thread', 'moby_prefetch', 'parallel_poses', 'pgo_training', 'pipeline_trace', 'gl_shader_trace', 'moby_prewarm', 'moby_fade_prewarm', 'moby_translucent_prewarm', 'moby_ordinary_prewarm', 'sparse_attach_palette', 'recover_frame_debt', 'recover_gentle', 'three_tick_budget', 'seed_umbris_bolt_parts', 'defer_late_pipeline_trims', 'trim_scene_plugins', 'trim_unused_text', 'tie_cap_200', 'tie_cap_120', 'tie_cap_100', 'tie_cap_160', 'tie_cap_planets', 'planet_policy', 'kalebo_selective_prop_cap', 'grid_height_uniform', 'world_index_relevant_keys', 'fresh_world_indices', 'mesh_slab_shared', 'fixed_prop_u16_indices', 'packed_tfrag', 'prop_simplify', 'prop_simplify_split_groups', 'tie_guarded_hold', 'world_lod_motion_hold', 'sea_skip_pool_l2', 'ocean_hold', 'pool_motion_bank', 'async_pipelines', 'play_script'}
            or type(value['seconds']) is not int or not 10 <= value['seconds'] <= 1800
            or type(value['height']) is not int or value['height'] not in (480, 416, 360, 300, 240, 192, 160)
            or value['aa'] not in ('original', 'off') or type(value['shadows']) is not bool
            or type(value['threads']) is not int or not 0 <= value['threads'] <= 4
            or any(type(value[name]) is not bool for name in ('cpu_diagnostics', 'disable_water', 'disable_moby_metal', 'disable_actor_arrays', 'direct_present', 'whole_system_timings', 'minimal_detail', 'terrain_lod1', 'terrain_u16', 'omit_shrubs', 'omit_ties', 'suppress_tie_raster', 'suppress_tie_vertices', 'position_only_tie', 'clip_tie_depth', 'fixed_tie_mip', 'approx_tie_fog', 'omit_sea', 'simple_sea', 'no_light', 'reuse_mesh_vertices', 'reuse_mesh_indices', 'reduce_distant_sparks', 'reduce_kalebo_traffic', 'fast_effects', 'spatial_moby_palette', 'disable_gizmos', 'trim_postprocess', 'skip_hidden_hero_palette', 'large_retained_fx', 'sky_batch', 'audio', 'audio_linear', 'audio_profile', 'audio_async', 'audio_async_profile', 'dense_dynamic_palette', 'dense_dynamic_palette_auto', 'dense_dynamic_palette_variable', 'dense_dynamic_palette_variable_auto', 'extract_profile', 'extract_single_thread', 'moby_prefetch', 'parallel_poses', 'pgo_training', 'pipeline_trace', 'gl_shader_trace', 'moby_prewarm', 'moby_fade_prewarm', 'moby_translucent_prewarm', 'moby_ordinary_prewarm', 'sparse_attach_palette', 'recover_frame_debt', 'recover_gentle', 'three_tick_budget', 'seed_umbris_bolt_parts', 'defer_late_pipeline_trims', 'trim_scene_plugins', 'trim_unused_text', 'tie_cap_200', 'tie_cap_120', 'tie_cap_100', 'tie_cap_160', 'tie_cap_planets', 'kalebo_selective_prop_cap', 'grid_height_uniform', 'world_index_relevant_keys', 'fresh_world_indices', 'mesh_slab_shared', 'fixed_prop_u16_indices', 'packed_tfrag', 'prop_simplify', 'prop_simplify_split_groups', 'tie_guarded_hold', 'world_lod_motion_hold', 'sea_skip_pool_l2', 'ocean_hold', 'pool_motion_bank', 'async_pipelines') if name in value)
            or ('play_script' in value and (not isinstance(value['play_script'], str)
                or not re.fullmatch(r'[A-Za-z0-9+.,: -]{1,1024}', value['play_script'])))
            or (value.get('terrain_u16') and value.get('terrain_lod1') is not True)
            or (value.get('dense_dynamic_palette_variable') and value.get('dense_dynamic_palette') is not True)
            or (value.get('dense_dynamic_palette_variable_auto') and
                (value.get('tie_cap_planets') is not True or 'dense_dynamic_palette_variable' in value
                 or value.get('dense_dynamic_palette') is False))
            or (value.get('dense_dynamic_palette_auto') and
                (value.get('tie_cap_planets') is not True or 'dense_dynamic_palette' in value))
            or ((value.get('audio_linear') or value.get('audio_profile') or value.get('audio_async') or value.get('audio_async_profile')) and value.get('audio') is not True)
            or (value.get('recover_gentle') and value.get('audio') is not True)
            or (value.get('recover_gentle') and value.get('recover_frame_debt'))
            or (sum(bool(value.get(name)) for name in ('tie_cap_100', 'tie_cap_120', 'tie_cap_160', 'tie_cap_200', 'tie_cap_planets')) > 1)
            or (value.get('kalebo_selective_prop_cap') and value.get('tie_cap_200') is not True)
            or (value.get('prop_simplify_split_groups') and value.get('prop_simplify') is not True)
            or (value.get('mesh_slab_shared') and value.get('fresh_world_indices') is not True)
            or (sum(bool(value.get(name)) for name in ('suppress_tie_raster', 'suppress_tie_vertices', 'position_only_tie', 'clip_tie_depth', 'fixed_tie_mip', 'approx_tie_fog')) > 1)
            or (value.get('audio_async_profile') and value.get('audio_async') is not True)
            or (value.get('moby_fade_prewarm') and value.get('moby_prewarm') is not True)
            or (value.get('moby_translucent_prewarm') and (value.get('moby_prewarm') is not True or value.get('moby_fade_prewarm') is not True))
            or (value.get('moby_ordinary_prewarm') and value.get('moby_translucent_prewarm') is not True)):
        raise ValueError('Invalid bounded normal-clock performance configuration')
    return value


def validate_game(game, root, arguments):
    """Only a typed capture workload may add game switches to the client."""
    if not isinstance(game, dict) or set(game) not in ({'dataset', 'dataset_id', 'receipt_sha256', 'level'}, {'dataset', 'dataset_id', 'receipt_sha256', 'level', 'performance'}):
        raise ValueError('Invalid typed game capture configuration')
    if 'performance' in game:
        validate_performance(game['performance'])
        report = Path(root) / 'performance.json'
        if report.exists() or report.is_symlink():
            raise ValueError('Performance report output is already occupied')
    if not isinstance(game['dataset'], str) or not re.fullmatch('[a-f0-9]{64}', str(game['dataset_id'])) or not re.fullmatch('[a-f0-9]{64}', str(game['receipt_sha256'])) or type(game['level']) is not int or not 0 <= game['level'] < 19:
        raise ValueError('Invalid game dataset identity or level')
    if game.get('performance', {}).get('kalebo_selective_prop_cap') and game['level'] != 16:
        raise ValueError('Selective prop cap is available only on Kalebo')
    if game.get('performance', {}).get('packed_tfrag') and game['level'] != 15:
        raise ValueError('Packed terrain screen is limited to Quartu')
    if game.get('performance', {}).get('spatial_moby_palette') and game['level'] != 9:
        raise ValueError('Spatial placed-moby palette screen is limited to Gaspar')
    if game.get('performance', {}).get('moby_ordinary_prewarm') and game['level'] != 15:
        raise ValueError('Ordinary moby prewarm is limited to Quartu')
    if game.get('performance', {}).get('prop_simplify') and (game['level'] not in (6, 9, 15, 16) or game['performance'].get('omit_ties')):
        raise ValueError('Experimental prop simplification requires Nebula, Gaspar, Quartu or Kalebo with props enabled')
    if any(game.get('performance', {}).get(name) for name in ('suppress_tie_raster', 'suppress_tie_vertices', 'position_only_tie', 'clip_tie_depth', 'fixed_tie_mip', 'approx_tie_fog')) and (game['level'] != 16 or game['performance'].get('omit_ties')):
        raise ValueError('Fixed-tie raster diagnostic requires Kalebo with ties enabled')
    dataset = Path(game['dataset'])
    expected = DATASETS / ('sha256-' + game['dataset_id'])
    if dataset != expected or not dataset.is_dir() or any(path.is_symlink() for path in [dataset, *dataset.parents]):
        raise ValueError('Game capture requires the exact immutable SD2 dataset')
    capture = Path(root) / 'frame.png'
    if arguments != ['--data-dir', str(dataset)] or capture.exists() or capture.is_symlink():
        raise ValueError('Game arguments or exclusive capture output differ')
    return dataset


def mount_game(game, root, arguments, context):
    """Change only the new worker's mount view; the shared card stays writable."""
    namespaces.require_worker(context)
    dataset = validate_game(game, root, arguments)
    linux = namespaces.Linux()
    linux.mount(dataset, dataset, flags=namespaces.BIND | namespaces.REC)
    namespaces.readonly_tree(linux, dataset)
    if not os.statvfs(dataset).f_flag & os.ST_RDONLY:
        raise RuntimeError('Game dataset bind mount is not read-only')
    return {'path': str(dataset), 'dataset_id': game['dataset_id'], 'receipt_sha256': game['receipt_sha256'], 'read_only': True}


def suppress_fixed_tie_raster(source, *, early=False, bank_free=False, position_only=False, clip_depth=False, fixed_mip=False):
    """Make a bounded fixed-tie diagnostic shader without changing the release."""
    anchor = b'''#ifdef RERAC_GLES
    // Cancel perspective interpolation for the GS screen-space attributes.
    out.color *= out.position.w;
#endif
    return out;
}

fn srgb_to_linear'''
    if (not isinstance(source, bytes) or len(source) > 128 * 1024 or source.count(anchor) != 1
            or any(type(value) is not bool for value in (early, bank_free, position_only, clip_depth, fixed_mip))
            or sum((early, bank_free, position_only, clip_depth, fixed_mip)) > 1):
        raise ValueError('Fixed-tie shader does not match the diagnostic anchor')
    if fixed_mip:
        depth = b'    out.depth = -position_world_to_view(world).z * 1024.0;'
        bias = b'    out.k = f32(bitcast<i32>(v.info) >> 20u) / 16.0;'
        sample = b'    let t = sample_world(in.uv, log2(in.depth / params.misc.x) + in.k, params.misc.y, duv, metadata);'
        if any(source.count(part) != 1 for part in (depth, bias, sample)):
            raise ValueError('Fixed-tie shader does not match the fixed-mip anchors')
        source = source.replace(depth, b'''#ifdef RERAC_FIXED_BAKED_TIE
    out.depth = 1.0;
#else
    out.depth = -position_world_to_view(world).z * 1024.0;
#endif''', 1)
        source = source.replace(bias, b'''#ifdef RERAC_FIXED_BAKED_TIE
    out.k = -256.0;
#else
    out.k = f32(bitcast<i32>(v.info) >> 20u) / 16.0;
#endif''', 1)
        return source.replace(sample, b'''#ifdef RERAC_VERTEX_DATA_TEXTURES
    var t: vec4<f32>;
    if (in.k == -256.0) {
        let enabled = (metadata & 0x80000000u) != 0u;
        let maximum = select(params.misc.y, f32((metadata >> 14u) & 15u), enabled);
        let level = min(1.0, maximum);
        var uv = in.uv;
        if (enabled) {
            let edge = 0.5 * exp2(level) / 128.0;
            if ((metadata & 256u) != 0u) { uv.x = clamp(uv.x, edge, 1.0 - edge); }
            if ((metadata & 512u) != 0u) { uv.y = clamp(uv.y, edge, 1.0 - edge); }
        }
        t = textureSampleLevel(tex, tex_sampler, uv, i32(metadata & 255u), level);
    } else {
        t = sample_world(in.uv, log2(in.depth / params.misc.x) + in.k, params.misc.y, duv, metadata);
    }
#else
    let t = sample_world(in.uv, log2(in.depth / params.misc.x) + in.k, params.misc.y, duv, metadata);
#endif''', 1)
    if clip_depth:
        depth = b'    out.depth = -position_world_to_view(world).z * 1024.0;'
        if source.count(depth) != 1:
            raise ValueError('Fixed-tie shader does not match the clip-depth anchor')
        return source.replace(depth, b'''#ifdef RERAC_FIXED_BAKED_TIE
    out.depth = out.position.w * 1024.0;
#else
    out.depth = -position_world_to_view(world).z * 1024.0;
#endif''', 1)
    if bank_free:
        bank = b'''    let word = tag >> 1u;
    let packed = fixed_tie_lods.words[word >> 2u][word & 3u];
    let lod = vec4<u32>((packed >> ((tag & 1u) * 16u)) & 0xffffu, 0u, 0u, 0u);'''
        fog = b'    out.fog = f32(lod.x >> 8u) / 255.0;'
        blend = b'        rgb = mix(read_fog().color.rgb, rgb, in.fog);'
        if any(source.count(part) != 1 for part in (bank, fog, blend)):
            raise ValueError('Fixed-tie shader does not match the bank-free anchors')
        source = source.replace(bank, b'    let lod = vec4<u32>(vlod, 0u, 0u, 0u);', 1)
        source = source.replace(fog, b'''#ifdef RERAC_FIXED_BAKED_TIE
    out.fog = -1.0;
#else
    out.fog = f32(lod.x >> 8u) / 255.0;
#endif''', 1)
        return source.replace(blend, b'''        var fog_factor = in.fog;
        if (fog_factor < 0.0) {
            let fp = read_fog().params;
            fog_factor = trunc(max(min(max(in.depth, 0.0) * fp.x + fp.y, fp.w), fp.z)) / 255.0;
        }
        rgb = mix(read_fog().color.rgb, rgb, fog_factor);''', 1)
    if early or position_only:
        start = b'@vertex\nfn vertex(v: TieVertex) -> TieVertexOutput {\n    var out: TieVertexOutput;\n'
        if source.count(start) != 1:
            raise ValueError('Fixed-tie shader does not match the diagnostic entrypoint')
        clip = b'''    out.position = position_world_to_clip(v.position);
    out.position.x = abs(out.position.x) + 2.0 * abs(out.position.w) + 1.0;
''' if position_only else b'    out.position = vec4<f32>(2.0, 2.0, 2.0, 1.0);\n'
        source = source.replace(start, start + b'''#ifdef RERAC_FIXED_BAKED_TIE
''' + clip + b'''    return out;
#else
''', 1)
        return source.replace(anchor, anchor.replace(b'    return out;\n}', b'    return out;\n#endif\n}'), 1)
    replacement = anchor.replace(b'    return out;\n}', b'''#ifdef RERAC_FIXED_BAKED_TIE
    // Diagnostic only: keep selection and vertex work but clip fixed props.
    out.position.x = abs(out.position.x) + 2.0 * abs(out.position.w) + 1.0;
#endif
    return out;
}''')
    return source.replace(anchor, replacement, 1)


def qualified_planet_simplifier():
    """Use only the runtime variant qualified by the per-planet samples."""
    try:
        info = json.loads((Path(__file__).parent.parent / 'build-info.json').read_text())
        return info.get('prop_simplifier_variant') == 'quarter-error'
    except (OSError, ValueError, AttributeError):
        return False


def game_environment(game, root):
    """Fixed first-scene capture, with isolated settings, saves and cache."""
    env = dict(RC_DATA_DIR=game['dataset'], RC_EXTRACTED=game['dataset'],
                RC_LEVEL=str(game['level']), RC_FRONTEND='0', RC_SCENE='0',
                RC_AUDIO='0', RC_SETTINGS_FILE='0', RC_SAVE_DIR='0', RC_CACHE='0',
                RC_WINDOW_SIZE='640x480', RC_ASPECT='4:3', RC_RESOLUTION='window', RC_FULLSCREEN='1',
                RC_PIPELINE_SYNC='1', RC_CAPTURE_WINDOW='1', RC_SCREENSHOT_FRAME='180',
                RC_SCREENSHOT=str(Path(root) / 'frame.png'), RC_RENDER_DIAG='0',
                RC_VERTEX_DATA_KEEP_STORAGE='0', RC_MESH_SLAB_DEFAULT_NODES='0',
                RC_STABLE_MASK='1', RC_SWAY='1', RC_INPUT_TRACE='1')
    if 'performance' in game:
        performance = validate_performance(game['performance'])
        if 'play_script' in performance:
            env['RC_PLAY_SCRIPT'] = performance['play_script']
        env.pop('RC_SCREENSHOT_FRAME')
        env.update(RC_PERF_SECONDS=str(performance['seconds']), RC_PERF_REPORT=str(Path(root) / 'performance.json'),
                   RC_RESOLUTION='window' if performance['height'] == 480 else str(performance['height']),
                   RC_GFX_ANTI_ALIASING=performance['aa'], RC_SHADOWS='1' if performance['shadows'] else '0',
                   RC_THREADS=str(performance['threads']), RC_NOVSYNC='1', RC_FRAME_CAP='0',
                   WGPU_GLES_TIMINGS='1', RUST_LOG='info,wgpu=warn,wgpu_hal::gles::egl=info,naga=warn',
                   RC_RENDER_DIAG='0', RC_INPUT_TRACE='0')
        if performance.get('pipeline_trace') is True:
            env['RC_PIPELINE_TRACE'] = '1'
        if performance.get('async_pipelines') is True:
            env['RC_PIPELINE_SYNC'] = '0'
        for field, variable in (('moby_prewarm', 'RC_MOBY_PREWARM'),
                                ('moby_fade_prewarm', 'RC_MOBY_FADE_PREWARM'),
                                ('moby_translucent_prewarm', 'RC_MOBY_TRANSLUCENT_PREWARM'),
                                ('moby_ordinary_prewarm', 'RC_MOBY_ORDINARY_PREWARM')):
            if field in performance:
                env[variable] = '1' if performance[field] else '0'
        if performance.get('sparse_attach_palette') is True:
            env['RC_SPARSE_ATTACH_PALETTE'] = '1'
        if performance.get('three_tick_budget') is True:
            env['RC_THREE_TICK_BUDGET'] = '1'
        if performance.get('recover_frame_debt') is True:
            env['RC_RECOVER_FRAME_DEBT'] = '1'
        if performance.get('recover_gentle') is True:
            env['RC_RECOVER_GENTLE'] = '1'
        if performance.get('seed_umbris_bolt_parts') is True:
            env['RC_SEED_UMBRIS_BOLT_PARTS'] = '1'
        if performance.get('defer_late_pipeline_trims') is True:
            env['RC_DEFER_LATE_PIPELINE_TRIMS'] = '1'
        if performance.get('trim_scene_plugins') is True:
            env['RC_TRIM_UNUSED_SCENE_PLUGINS'] = '1'
        if performance.get('trim_unused_text') is True:
            env['RC_TRIM_UNUSED_TEXT'] = '1'
        if performance.get('tie_cap_200') is True:
            env['RC_TIE_MAX_DISTANCE'] = '200'
        if performance.get('tie_cap_120') is True:
            env['RC_TIE_MAX_DISTANCE'] = '120'
        if performance.get('tie_cap_100') is True:
            env['RC_TIE_MAX_DISTANCE'] = '100'
        if performance.get('tie_cap_160') is True:
            env['RC_TIE_MAX_DISTANCE'] = '160'
        if performance.get('tie_cap_planets') is True:
            env['RC_TIE_MAX_DISTANCE'] = 'planet-performance'
            if 'planet_policy' in performance:
                policy = performance['planet_policy']
                env['RC_PLANET_PERFORMANCE_POLICY'] = f"1:{policy['lod1']}:{policy['terrain_u16']}:{policy['prop_u16']}"
        if performance.get('kalebo_selective_prop_cap') is True:
            env['RC_KALEBO_SELECTIVE_PROP_CAP'] = '1'
        if performance.get('grid_height_uniform') is True:
            env['RC_GRID_HEIGHT_UNIFORM'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('grid_height_uniform') is False:
            env['RC_GRID_HEIGHT_UNIFORM'] = '0'
        if performance.get('world_index_relevant_keys') is True:
            env['RC_WORLD_INDEX_RELEVANT_KEYS'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('world_index_relevant_keys') is False:
            env['RC_WORLD_INDEX_RELEVANT_KEYS'] = '0'
        if performance.get('fresh_world_indices') is True:
            env['RC_WORLD_INDEX_FRESH'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('fresh_world_indices') is False:
            env['RC_WORLD_INDEX_FRESH'] = '0'
        if performance.get('mesh_slab_shared') is True:
            env['RC_MESH_SLAB_SHARED'] = '1'
        if performance.get('packed_tfrag') is True:
            env['RC_EXPERIMENTAL_PACKED_TFRAG'] = '1'
        if performance.get('terrain_u16') is True:
            env['RC_EXPERIMENTAL_TFRAG_U16'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('terrain_u16') is False:
            env['RC_EXPERIMENTAL_TFRAG_U16'] = '0'
        if performance.get('fixed_prop_u16_indices') is True:
            env['RC_FIXED_PROP_U16_INDICES'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('fixed_prop_u16_indices') is False:
            env['RC_FIXED_PROP_U16_INDICES'] = '0'
        if performance.get('prop_simplify') is True:
            env['RC_EXPERIMENTAL_PROP_SIMPLIFY'] = '1'
            env['RC_PROP_SIMPLIFY_LIBRARY'] = str(Path(__file__).parent / 'compat/libmeshopt.so')
        elif performance.get('tie_cap_planets') is True and performance.get('prop_simplify') is False:
            env['RC_EXPERIMENTAL_PROP_SIMPLIFY'] = '0'
        elif performance.get('tie_cap_planets') is True and qualified_planet_simplifier():
            env['RC_EXPERIMENTAL_PROP_SIMPLIFY'] = 'auto'
            env['RC_PROP_SIMPLIFY_LIBRARY'] = str(Path(__file__).parent / 'compat/libmeshopt.so')
        if performance.get('prop_simplify_split_groups') is True:
            env['RC_PROP_SIMPLIFY_SPLIT_GROUPS'] = '1'
        if performance.get('tie_guarded_hold') is True:
            env['RC_TIE_GUARDED_HOLD'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('tie_guarded_hold') is False:
            env['RC_TIE_GUARDED_HOLD'] = '0'
        if performance.get('world_lod_motion_hold') is True:
            env['RC_WORLD_LOD_MOTION_HOLD'] = '1'
        if performance.get('sea_skip_pool_l2') is True:
            env['RC_SEA_SKIP_POOL_L2'] = '1'
        if performance.get('ocean_hold') is True:
            env['RC_OCEAN_HOLD'] = '1'
        if performance.get('pool_motion_bank') is True:
            env['RC_POOL_MOTION_BANK'] = '1'
        if performance.get('gl_shader_trace') is True:
            env['RUST_LOG'] += ',wgpu_hal::gles::device=debug'
        if performance.get('cpu_diagnostics') is True:
            env.update(RC_CPU_DIAGNOSTICS='1', WGPU_GLES_COMMAND_TIMINGS='1')
        if performance.get('disable_water') is True:
            env['RC_WATER'] = '0'
        if performance.get('disable_moby_metal') is True:
            env['RC_MOBY_METAL'] = '0'
        if performance.get('disable_actor_arrays') is True:
            env['RC_ACTOR_TEXTURE_ARRAYS'] = '0'
        if performance.get('direct_present') is True:
            env['RC_DIRECT_PRESENT'] = '1'
        if performance.get('minimal_detail') is True:
            env['RC_HANDHELD_MINIMAL_DETAIL'] = '1'
        if performance.get('terrain_lod1') is True:
            env['RC_TFRAG_FIXED_LOD1'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('terrain_lod1') is False:
            env['RC_TFRAG_FIXED_LOD1'] = '0'
        if performance.get('omit_shrubs') is True:
            env['RC_NO_SHRUBS'] = '1'
        if performance.get('omit_ties') is True:
            env['RC_NO_TIES'] = '1'
        if performance.get('omit_sea') is True:
            env['RC_SEA'] = '0'
        if performance.get('simple_sea') is True:
            env['RC_SIMPLE_SEA'] = '1'
        if performance.get('no_light') is True:
            env['RC_NO_LIGHT'] = '1'
        if performance.get('reuse_mesh_vertices') is True:
            env['RC_MESH_REUSE_VERTEX'] = '1'
        if performance.get('reuse_mesh_indices') is True:
            env['RC_MESH_REUSE_INDEX'] = '1'
        if performance.get('reduce_distant_sparks') is True:
            env['RC_REDUCE_DISTANT_SPARKS'] = '1'
        if performance.get('reduce_kalebo_traffic') is True:
            env['RC_REDUCE_KALEBO_TRAFFIC'] = '1'
        if performance.get('fast_effects') is True:
            env['RC_FAST_EFFECTS'] = '1'
        if 'dense_dynamic_palette' in performance:
            env['RC_DENSE_DYNAMIC_PALETTE_SCREEN'] = '1' if performance['dense_dynamic_palette'] else '0'
        if 'dense_dynamic_palette_variable' in performance:
            env['RC_DENSE_DYNAMIC_VARIABLE_SCREEN'] = '1' if performance['dense_dynamic_palette_variable'] else '0'
        if 'spatial_moby_palette' in performance:
            env['RC_SPATIAL_MOBY_PALETTE'] = '1' if performance['spatial_moby_palette'] else '0'
        elif performance.get('tie_cap_planets') is True:
            # The game applies this only on Gaspar, including after a level
            # transition from a different starting planet.
            env['RC_SPATIAL_MOBY_PALETTE'] = '1'
        if 'disable_gizmos' in performance:
            env['RC_DISABLE_GIZMOS'] = '1' if performance['disable_gizmos'] else '0'
        if 'trim_postprocess' in performance:
            env['RC_TRIM_UNUSED_POSTPROCESS'] = '1' if performance['trim_postprocess'] else '0'
        if performance.get('skip_hidden_hero_palette') is True:
            env['RC_SKIP_HIDDEN_HERO_PALETTE'] = '1'
        if performance.get('large_retained_fx') is True:
            env['RC_LARGE_RETAINED_FX'] = '1'
        if performance.get('sky_batch') is True:
            env['RC_SKY_BATCH'] = '1'
        if performance.get('audio') is True:
            env['RC_AUDIO'] = '1'
        if performance.get('audio_linear') is True:
            env['RC_AUDIO_LINEAR'] = '1'
        if performance.get('audio_profile') is True:
            env['RC_AUDIO_PROFILE'] = '1'
        if performance.get('audio_async') is True:
            env['RC_AUDIO_ASYNC'] = '1'
        if performance.get('audio_async_profile') is True:
            env['RC_AUDIO_ASYNC_PROFILE'] = '1'
        if performance.get('extract_profile') is True:
            env['RC_EXTRACT_PROFILE'] = '1'
        if performance.get('extract_single_thread') is True:
            env['RC_EXTRACT_SINGLE_THREAD'] = '1'
        if performance.get('moby_prefetch') is True:
            env['RC_MOBY_PREFETCH'] = '1'
        if performance.get('parallel_poses') is True:
            env['RC_PARALLEL_POSES'] = '1'
        elif performance.get('tie_cap_planets') is True and performance.get('parallel_poses') is False:
            env['RC_PARALLEL_POSES'] = '0'
        if performance.get('whole_system_timings') is True:
            env.update(RC_WHOLE_SYSTEM_TIMINGS='1', RC_CPU_DIAGNOSTICS='1')
    return env


def play_environment(game, root, brightness):
    """Interactive session: normal boot and persistent SD2 card/settings."""
    if brightness not in ('0', '1', '2'):
        raise ValueError('Brightness must be 0, 1 or 2')
    env = game_environment(game, root)
    # Benchmarks have a scripted scene, a timer and an automatic screenshot.
    # None of those may constrain a real play session.
    for name in ('RC_LEVEL', 'RC_FRONTEND', 'RC_SCENE', 'RC_PLAY_SCRIPT',
                 'RC_PERF_SECONDS', 'RC_PERF_REPORT', 'RC_SCREENSHOT',
                 'RC_SCREENSHOT_FRAME', 'RC_CAPTURE_WINDOW', 'RC_RESOLUTION',
                 'RC_ASPECT', 'RC_GFX_ANTI_ALIASING', 'WGPU_GLES_TIMINGS'):
        env.pop(name, None)
    env.update(RC_SETTINGS_FILE='/mnt/sdcard/rerac/port/settings.toml',
               RC_SAVE_DIR='/mnt/sdcard/rerac/port/memcard',
               RC_AUDIO='1', RC_HANDHELD_EXIT_CHORD='1',
               RC_DIRECT_PRESENT='1', RC_HANDHELD_BRIGHTNESS=brightness)
    return env


def environment(bundle, display, egl, sdl, *, sdl_settings=None, cleanup_library=None, platform_profile=None):
    bundle, egl, sdl = Path(bundle), Path(egl), Path(sdl)
    if not re.fullmatch(r':[0-9]{1,3}', display):
        raise ValueError('Expected the owned private X11 display')
    for path in [bundle, egl, sdl]:
        if not path.is_absolute() or not path.exists():
            raise ValueError('Client libraries/runtime need existing absolute paths')
    crusty = bundle / 'lib_aarch64/graphics/crusty_x11egl/libcrusty.so'
    if not crusty.is_file() or not egl.is_file() or not sdl.is_file():
        raise ValueError('Missing pinned client/OS graphics libraries')
    for name in ['share/X11/locale/compose.dir', 'share/X11/locale/en_US.UTF-8/Compose']:
        if not (bundle / name).is_file():
            raise ValueError('Missing pinned X11 Compose data')
    settings = sdl_settings or {}
    allowed = {'SDL_ROTATION': {'0', '1', '2', '3'}, 'SDL_HQ_SCALER': {'0', '1', '2', '3', '4'}, 'SDL_BLITTER_DISABLED': {'0', '1'}}
    if any(key not in allowed or value not in allowed[key] for key, value in settings.items()):
        raise ValueError('Unexpected SDL board setting')
    env = {key: value for key, value in weston.environment(bundle, temporary='/tmp/rr-scratch').items() if not key.startswith(('SDL_', 'LIBGL_', 'GALLIUM_', 'EGL_'))}
    # winit prefers an advertised Wayland display. This mode implements X11
    # EGL, while Crusty's own backend has a separate private Wayland name.
    env.pop('WAYLAND_DISPLAY', None)
    env.pop('WAYLAND_SOCKET', None)
    env.update(DISPLAY=display,
               LC_ALL='C.UTF-8', XLOCALEDIR='/tmp/share/X11/locale',
               LD_PRELOAD=str(crusty), LD_LIBRARY_PATH=str(crusty.parent) + ':' + str(bundle / 'lib_aarch64/extra_wayland') + ':' + str(bundle / 'lib_aarch64'),
               CRUSTY_LIBEGL=str(egl), CRUSTY_LIBSDL=str(sdl), CRUSTY_GLES='32', CRUSTY_RESOLUTION='640x480',
               CRUSTY_SHOW_CURSOR='0', CRUSTY_FPS='0', CRUSTY_WLMODE='0', CRUSTY_WLDISP='wayland-rerac',
               WGPU_BACKEND='gl', **settings)
    env.update(platform_environment(platform_profile))
    if cleanup_library is not None:
        cleanup_library = Path(cleanup_library)
        if not cleanup_library.is_absolute() or cleanup_library.is_symlink() or not cleanup_library.is_file():
            raise ValueError('Missing owned EGL cleanup adapter')
        env['LD_PRELOAD'] = str(cleanup_library) + ':' + str(crusty)
        env['WGPU_GLES_USE_GLOBAL_EGL'] = '1'
    return env
