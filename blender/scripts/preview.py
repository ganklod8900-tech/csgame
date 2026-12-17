"""Cycles look development renders. Inputs are the saved Blender source files."""
from kit import *
import sys
def aim(o,target):o.rotation_euler=(Vector(target)-o.location).to_track_quat('-Z','Y').to_euler()
def preview(path,tag,eye,look,lens=32,orth=0,film=(1024,576),samples=4,is_map=False,frame=1):
    bpy.ops.wm.open_mainfile(filepath=output('blender/'+path+'.blend'),load_ui=False)
    scene=bpy.context.scene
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
    cam=obj('Camera',bpy.data.cameras.new('Camera'))
    cam.location=eye;cam.data.lens=lens;cam.data.clip_start=.012;cam.data.clip_end=510;aim(cam,look)
    if orth:cam.data.type='ORTHO';cam.data.ortho_scale=orth
    scene.camera=cam
    scene.render.engine='CYCLES';scene.cycles.samples=samples;scene.cycles.use_denoising=False
    scene.cycles.max_bounces=2;scene.cycles.diffuse_bounces=1;scene.cycles.glossy_bounces=1
    scene.render.resolution_x,scene.render.resolution_y=film;scene.render.resolution_percentage=100
    scene.view_settings.view_transform='AgX';scene.view_settings.look='AgX - Medium High Contrast'
    scene.render.filepath=output('docs/images/'+tag+'.png')
    bpy.ops.render.render(write_still=True)
