import bpy
import addon_utils
import importlib
import json
import hashlib
import math
import os
import sys
from mathutils import Vector

addon_utils.enable(module_name='bl_ext.user_default.mpfb', default_set=True)
prefs = bpy.context.preferences.addons['bl_ext.user_default.mpfb'].preferences
prefs.mpfb_second_root = '/tmp/av-mpfb/system'
prefs.mpfb_user_data = '/tmp/av-mpfb/user'
bpy.ops.wm.save_userpref()

def dynamic_import(absolute_package_str, key):
    for module_name in sys.modules:
        if module_name.endswith(absolute_package_str):
            module = importlib.import_module(module_name)
            if not hasattr(module, key):
                raise AttributeError(f'Module {module_name} does not have attribute {key}')
            return getattr(module, key)
    raise ValueError(f'No module found with name ending in {absolute_package_str}')

HumanService = dynamic_import('mpfb.services.humanservice', 'HumanService')
AssetService = dynamic_import('mpfb.services.assetservice', 'AssetService')
HumanObjectProperties = dynamic_import('mpfb.entities.objectproperties', 'HumanObjectProperties')
TargetService = dynamic_import('mpfb.services.targetservice', 'TargetService')
LocationService = dynamic_import('mpfb.services.locationservice', 'LocationService')
LocationService.update_second_root()

PEOPLE = [
    dict(name='Avery', gender=0.0, african=0.0, asian=0.0, caucasian=1.0, age=0.15, height=0.50, weight=0.45, muscle=0.35,
         skin='young_caucasian_female.mhmat', hair='short02.mhclo', clothes='female_casualsuit02.mhclo', camera_x=-0.16, background=(0.10, 0.12, 0.16),
         targets={'head-oval': 0.60, 'nose-scale-horiz-decr': 0.35, 'mouth-scale-horiz-decr': 0.25,
                  'l-eye-scale-decr': 0.20, 'r-eye-scale-decr': 0.20, 'chin-width-decr': 0.25}),
    dict(name='Blake', gender=1.0, african=0.0, asian=0.0, caucasian=1.0, age=0.85, height=0.50, weight=0.55, muscle=0.55,
         skin='old_caucasian_male.mhmat', hair='short01.mhclo', clothes='male_casualsuit01.mhclo', camera_x=0.14, background=(0.12, 0.14, 0.12),
         targets={'head-square': 0.65, 'nose-scale-horiz-incr': 0.45, 'nose-hump-incr': 0.35,
                  'mouth-upperlip-volume-decr': 0.30, 'chin-bones-incr': 0.40, 'head-scale-vert-incr': 0.25}),
    dict(name='Casey', gender=0.0, african=1.0, asian=0.0, caucasian=0.0, age=0.35, height=0.50, weight=0.48, muscle=0.40,
         skin='young_african_female.mhmat', hair='afro01.mhclo', clothes='female_sportsuit01.mhclo', camera_x=-0.10, background=(0.14, 0.11, 0.15),
         targets={'head-round': 0.55, 'nose-width1-incr': 0.50, 'nose-flaring-incr': 0.35,
                  'mouth-lowerlip-volume-incr': 0.45, 'l-cheek-volume-incr': 0.35, 'r-cheek-volume-incr': 0.35, 'chin-width-incr': 0.25}),
    dict(name='Devon', gender=1.0, african=1.0, asian=0.0, caucasian=0.0, age=0.65, height=0.50, weight=0.62, muscle=0.50,
         skin='middleage_african_male.mhmat', hair='short03.mhclo', clothes='male_worksuit01.mhclo', camera_x=0.18, background=(0.10, 0.13, 0.17),
         targets={'head-rectangular': 0.60, 'head-scale-horiz-incr': 0.30, 'nose-scale-depth-incr': 0.45,
                  'nose-base-down': 0.30, 'mouth-scale-vert-decr': 0.30, 'chin-prominent-incr': 0.45, 'forehead-trans-backward': 0.25}),
    dict(name='Emery', gender=0.0, african=0.0, asian=1.0, caucasian=0.0, age=0.25, height=0.50, weight=0.42, muscle=0.30,
         skin='young_asian_female.mhmat', hair='long01.mhclo', clothes='female_elegantsuit01.mhclo', camera_x=-0.14, background=(0.15, 0.12, 0.14),
         targets={'head-invertedtriangular': 0.55, 'head-scale-vert-decr': 0.20, 'nose-scale-vert-decr': 0.35,
                  'nose-point-up': 0.25, 'l-eye-scale-incr': 0.25, 'r-eye-scale-incr': 0.25,
                  'mouth-upperlip-volume-incr': 0.35, 'chin-height-decr': 0.30}),
    dict(name='Finley', gender=1.0, african=0.0, asian=1.0, caucasian=0.0, age=0.75, height=0.50, weight=0.52, muscle=0.35,
         skin='old_asian_male.mhmat', hair='short04.mhclo', clothes='male_elegantsuit01.mhclo', camera_x=0.10, background=(0.11, 0.13, 0.15),
         targets={'head-triangular': 0.50, 'head-age-incr': 0.50, 'nose-hump-incr': 0.50, 'nose-point-down': 0.35,
                  'mouth-angles-down': 0.25, 'l-cheek-volume-decr': 0.35, 'r-cheek-volume-decr': 0.35, 'forehead-scale-vert-incr': 0.30}),
    dict(name='Gray', gender=0.0, african=0.0, asian=0.0, caucasian=1.0, age=0.45, height=0.50, weight=0.50, muscle=0.32,
         skin='middleage_caucasian_female.mhmat', hair='bob01.mhclo', clothes='female_casualsuit01.mhclo', camera_x=-0.08, background=(0.13, 0.15, 0.12),
         targets={'head-diamond': 0.55, 'nose-scale-horiz-decr': 0.50, 'nose-scale-vert-incr': 0.35,
                  'mouth-scale-horiz-incr': 0.35, 'l-eye-trans-out': 0.25, 'r-eye-trans-out': 0.25,
                  'l-cheek-bones-incr': 0.30, 'r-cheek-bones-incr': 0.30}),
    dict(name='Harper', gender=1.0, african=0.0, asian=0.0, caucasian=1.0, age=0.55, height=0.50, weight=0.58, muscle=0.48,
         skin='young_caucasian_male2.mhmat', hair='short01.mhclo', clothes='male_casualsuit04.mhclo', camera_x=0.16, background=(0.12, 0.11, 0.16),
         targets={'head-fat-incr': 0.45, 'head-scale-depth-incr': 0.30, 'nose-volume-incr': 0.45,
                  'nose-nostrils-width-incr': 0.40, 'mouth-lowerlip-height-incr': 0.35, 'chin-cleft-incr': 0.30, 'head-round': 0.35}),
]

OUT = '/tmp/av-mpfb/people'
os.makedirs(OUT, exist_ok=True)
manifest = {
    'renderer': 'Blender ' + bpy.app.version_string,
    'generator': 'MPFB2 2.0.8 (repacked only for Blender extension layout)',
    'addon_sha256': hashlib.sha256(open('/tmp/av-mpfb/mpfb-2.0.8.zip', 'rb').read()).hexdigest(),
    'system_assets_sha256': hashlib.sha256(open('/tmp/av-mpfb/makehuman_system_assets_cc0.zip', 'rb').read()).hexdigest(),
    'asset_license': 'CC0 1.0 Universal; MPFB source GPL-3.0-or-later; output explicitly unrestricted by MakeHuman team',
    'license_evidence': [
        'https://raw.githubusercontent.com/makehumancommunity/mpfb2/master/LICENSE.md',
        'https://raw.githubusercontent.com/makehumancommunity/mpfb2/master/LICENSE.ASSETS.md',
        'https://raw.githubusercontent.com/makehumancommunity/mpfb2/master/LICENSE.CODE.md',
        'https://static.makehumancommunity.org/assets/assetpacks/makehuman_system_assets.html',
    ],
    'people': [],
}

def point_at(obj, target):
    obj.rotation_euler = (Vector(target) - obj.location).to_track_quat('-Z', 'Y').to_euler()

for index, config in enumerate(PEOPLE, 1):
    bpy.ops.object.select_all(action='SELECT')
    bpy.ops.object.delete(use_global=False)
    human = HumanService.create_human()
    bpy.context.view_layer.objects.active = human
    human.select_set(True)
    for key in ('gender', 'african', 'asian', 'caucasian', 'age', 'height', 'weight', 'muscle'):
        HumanObjectProperties.set_value(key, config[key], entity_reference=human)
    TargetService.reapply_macro_details(human)
    for target_name, weight in config.get('targets', {}).items():
        target_path = TargetService.target_full_path(target_name)
        if target_path is None:
            raise RuntimeError(f"Missing facial target {target_name}")
        TargetService.load_target(human, target_path, weight=weight)
    skin = AssetService.find_asset_absolute_path(config['skin'], asset_subdir='skins')
    if skin is None:
        raise RuntimeError(f"Missing skin {config['skin']}")
    HumanService.set_character_skin(skin, human, skin_type='MAKESKIN')
    assets = [
        ('eyes', 'low-poly.mhclo', 'Eyes'),
        ('eyebrows', 'eyebrow001.mhclo', 'Eyebrows'),
        ('eyelashes', 'eyelashes01.mhclo', 'Eyelashes'),
        ('tongue', 'tongue01.mhclo', 'Tongue'),
        ('teeth', 'teeth_base.mhclo', 'Teeth'),
        ('hair', config['hair'], 'Hair'),
        ('clothes', config['clothes'], 'Clothes'),
    ]
    for subdir, filename, asset_type in assets:
        path = AssetService.find_asset_absolute_path(filename, asset_subdir=subdir)
        if path is None:
            raise RuntimeError(f'Missing {asset_type}: {filename}')
        HumanService.add_mhclo_asset(path, human, asset_type=asset_type)

    scene = bpy.context.scene
    scene.render.engine = 'CYCLES'
    scene.cycles.device = 'CPU'
    scene.cycles.samples = 32
    scene.cycles.use_denoising = True
    scene.render.threads_mode = 'FIXED'
    scene.render.threads = 4
    scene.render.resolution_x = 640
    scene.render.resolution_y = 640
    scene.render.resolution_percentage = 100
    scene.render.image_settings.file_format = 'PNG'
    scene.view_settings.view_transform = 'AgX'
    scene.world.color = config['background']
    filename = f'person-{index}.png'
    scene.render.filepath = os.path.join(OUT, filename)

    bpy.context.view_layer.update()
    depsgraph = bpy.context.evaluated_depsgraph_get()
    evaluated_human = human.evaluated_get(depsgraph)
    head_top = max((human.matrix_world @ vertex.co).z for vertex in evaluated_human.data.vertices)
    target_z = head_top - 0.12
    camera_data = bpy.data.cameras.new('PortraitCamera')
    camera = bpy.data.objects.new('PortraitCamera', camera_data)
    scene.collection.objects.link(camera)
    camera.location = (config['camera_x'], -1.8, target_z + 0.05)
    camera_data.lens = 85
    point_at(camera, (0.0, 0.0, target_z))
    scene.camera = camera
    for name, location, energy, size in [
        ('Key', (-2.0, -2.5, 3.0), 450.0, 2.0),
        ('Fill', (2.0, -1.5, 2.2), 250.0, 2.0),
        ('Rim', (0.5, 1.5, 2.8), 350.0, 1.5),
    ]:
        light_data = bpy.data.lights.new(name, type='AREA')
        light_data.energy = energy
        light_data.shape = 'DISK'
        light_data.size = size
        light = bpy.data.objects.new(name, light_data)
        scene.collection.objects.link(light)
        light.location = location
        point_at(light, (0.0, 0.0, 1.4))
    bpy.ops.render.render(write_still=True)
    record = dict(config)
    record['file'] = filename
    record['head_top'] = head_top
    record['camera_target_z'] = target_z
    record['sha256'] = hashlib.sha256(open(scene.render.filepath, 'rb').read()).hexdigest()
    manifest['people'].append(record)
    print('Rendered', config['name'], filename, flush=True)

with open(os.path.join(OUT, 'manifest.json'), 'w') as output:
    json.dump(manifest, output, indent=2, sort_keys=True)
    output.write('\n')
print('Wrote', os.path.join(OUT, 'manifest.json'))
