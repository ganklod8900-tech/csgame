"""Cycles look development renders. Inputs are the saved Blender source files."""
from kit import *
def outfit(scene,weapon,action):
    """Append the editable world weapon and attach it to the posed operator."""
    rig=bpy.data.objects['Operator']
    tracks=rig.animation_data.nla_tracks
    for t in tracks:t.mute=t.name!=action
    assert action in tracks
    with bpy.data.libraries.load(output('blender/weapons/'+weapon+'_world.blend'), link=False) as (src,dst):
        dst.objects=list(src.objects)
    for ob in dst.objects:scene.collection.objects.link(ob)
    scene.frame_set(scene.frame_current)
    anchor=rig.pose.bones['Weapon']
    grip=bpy.data.objects['Grip']
    grip.matrix_world=(rig.matrix_world@anchor.matrix@anchor.bone.matrix_local.inverted()@
                       Matrix.Translation(anchor.bone.head_local))
    bpy.ops.mesh.primitive_plane_add(size=240, location=(0,0,-.002))
    floor=bpy.context.object
    material=bpy.data.materials.new('Backdrop')
    material.use_nodes=True
    surface=material.node_tree.nodes.get('Principled BSDF')
    surface.inputs['Base Color'].default_value=(.021,.037,.053,1.)
    surface.inputs['Roughness'].default_value=.52
    floor.data.materials.append(material)

def aim(o,target):o.rotation_euler=(Vector(target)-o.location).to_track_quat('-Z','Y').to_euler()
def preview(path,tag,eye,look,lens=32,orth=0,film=(1024,576),samples=4,is_map=False,frame=1,kit=None):
    bpy.ops.wm.open_mainfile(filepath=output('blender/'+path+'.blend'),load_ui=False)
    scene=bpy.context.scene
    scene.frame_set(frame)
    if kit:outfit(scene,*kit)
    if path in ['props/link','props/link_world']:
        for part in scene.objects:
            if part.animation_data:
                for track in part.animation_data.nla_tracks:
                    track.mute=track.name!='Pair'
        scene.frame_set(frame)
    if path in ('maps/caldera','maps/fjell'):
        with bpy.data.libraries.load(output('blender/props/'+path.split('/')[-1]+'_drive.blend'),link=False) as (src,dst):
            dst.objects=list(src.objects)
        for part in dst.objects:
            scene.collection.objects.link(part)
            if part.animation_data:
                for track in part.animation_data.nla_tracks:
                    track.mute=track.name!='Current'
        scene.frame_set(frame)

    scene.world=bpy.data.worlds.new('Atmosphere')
    scene.world.use_nodes=True
    nodes=scene.world.node_tree.nodes
    bg=nodes['Background'];bg.inputs[0].default_value=(.44,.65,.93,1);bg.inputs[1].default_value=.84
    if is_map:
        sky=nodes.new('ShaderNodeTexSky');sky.sky_type='NISHITA';sky.sun_elevation=deg(41);sky.sun_rotation=deg(142)
        sky.sun_disc=False;sky.altitude=190;sky.air_density=1.2;sky.dust_density=.72
        scene.world.node_tree.links.new(sky.outputs[0],bg.inputs[0]);bg.inputs[1].default_value=.32
    sun=obj('Sun',bpy.data.lights.new('Sun','SUN'));sun.data.energy=5.1 if is_map else 1.45;sun.data.angle=deg(3)
    sun.location=(-15,-8,21);aim(sun,(0,0,0))
    if not is_map:
        for p,col,w,size1 in [((1.1,-.8,1.5),(1,.75,.57),41,1.05),((-1.19,.81,.52),(.23,.59,1),86,.72),((.0,1.2,.72),(.61,1,.97),39,.6)]:
            light=obj('Strip',bpy.data.lights.new('Strip','AREA'));light.data.color=col;light.data.energy=w
            light.location=Vector(p)*max(1,orth)+Vector(look);light.data.size=size1*max(1,orth);aim(light,look)
        bg.inputs[0].default_value=(.19,.27,.36,1)
    if kit:
        bg.inputs[0].default_value=(.12,.16,.22,1)
        rim=obj('Rim',bpy.data.lights.new('Rim','AREA'))
        rim.data.energy=82;rim.data.color=(.31,.87,1.) if tag=='sounder' else (1.,.50,.19)
        rim.location=(-.43,-.78,2.23)
        rim.data.shape='RECTANGLE';rim.data.size=.84;rim.data.size_y=1.6
        aim(rim,look)
    cam=obj('Camera',bpy.data.cameras.new('Camera'))
    cam.location=eye;cam.data.lens=lens;cam.data.clip_start=.012;cam.data.clip_end=510;aim(cam,look)
    if orth:cam.data.type='ORTHO';cam.data.ortho_scale=orth
    scene.camera=cam
    scene.render.engine='CYCLES';scene.cycles.samples=samples;scene.cycles.use_denoising=False
    if is_map:
        scene.cycles.use_adaptive_sampling=True
        scene.cycles.adaptive_threshold=.022
        scene.cycles.adaptive_min_samples=16
        scene.cycles.sample_clamp_indirect=3
        # Distribution builds of Cycles can omit OpenImageDenoise.
        # The same scene also works on stock Blender releases with denoising.
        import _cycles
        scene.cycles.use_denoising=getattr(_cycles,'with_openimagedenoise',False)
    scene.cycles.max_bounces=2;scene.cycles.diffuse_bounces=1;scene.cycles.glossy_bounces=1
    scene.render.resolution_x,scene.render.resolution_y=film;scene.render.resolution_percentage=100
    scene.view_settings.view_transform='AgX';scene.view_settings.look='AgX - Medium High Contrast'
    scene.render.filepath=output('docs/images/'+tag+'.png')
    bpy.ops.render.render(write_still=True)
