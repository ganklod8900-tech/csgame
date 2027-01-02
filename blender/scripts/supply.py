"""Two editable supply objects and Blender Cycles portraits for the buy menu.

Run blender -b -t 4 --factory-startup --python-exit-code 1 -P blender/scripts/supply.py
Append -- --rebuild-props to replace both authored .blend files from this script.
Weapons are read from the existing third-person source files without saving them.
"""
import math
from pathlib import Path
import sys

import bpy
from mathutils import Vector, Quaternion

sys.path.insert(0, str(Path(__file__).resolve().parent))
from kit import Mesh, mat, obj, reset, root, save

W, H = 512, 208
WEAPONS = ("rift", "aster", "kestrel", "flux", "quarry", "mist", "pulse")
GEAR = ("carrier", "tester")


def materials():
    mat("nylon", "384955", .88)
    mat("cordura", "5a756f", .83)
    mat("kevlar", "28343b", .75)
    mat("braid", "111c23", .66)
    mat("metal", "a9b7bb", .32, .8)
    mat("edge", "50707a", .32, .64)
    mat("shell", "ebebd7", .34, .28)
    mat("rescue", "fc7537", .39, .26)
    mat("phosphor", "6bffd8", .27, 0, glow=2.5)
    mat("screen", "081b24", .22, .19)
    mat("strap", "c1ab82", .86)


def cord(mesh, points, radius, material):
    for a, b in zip(points, points[1:]):
        mesh.tube(a, b, radius, material, 10)
    for p in points[1:-1]:
        mesh.sphere(p, (radius,)*3, material, 10, 6)


def carrier():
    shell = Mesh("Plate pocket")
    trim = Mesh("Cummerbund")
    top = Mesh("Yoke")
    # All profiles here use the local Y/Z plane in metres.
    outline = [(-.142, -.151), (-.159, -.068), (-.156, .075), (-.108, .15),
               (-.056, .147), (-.033, .128), (.033, .128), (.056, .147),
               (.108, .15), (.156, .075), (.159, -.068), (.142, -.151)]
    shell.prism(outline, .051, "kevlar")
    shell.prism([(y*.954,z*.965) for y,z in outline], .018, "cordura", (.026,0,0))
    cord(shell, [(.035, y*.93, z*.935) for y,z in outline+[outline[0]]], .0027, "nylon")
    for sign in (-1, 1):
        # Shoulder loops curve behind the top edge. The front buckle is separate.
        y = sign*.093
        loop = [(-.044,y,.07), (-.06,y,.163), (-.044,y,.211),
                (-.017,y,.225), (.013,y,.221), (.038,y,.184), (.044,y,.105)]
        for a,b in zip(loop,loop[1:]):
            d = Vector(b)-Vector(a)
            top.box((Vector(a)+Vector(b))*.5, (.02,.056,d.length+.009),
                    "nylon", d.to_track_quat('Z','Y').to_matrix(), .005)
        top.box((.05,y,.135),(.024,.064,.061),"braid",b=.007)
        top.box((.067,y,.14),(.012,.046,.036),"edge",b=.004)
        for dz in (-.009,.009):
            top.box((.074,y,.14+dz),(.006,.039,.005),"braid",b=.001)
        top.box((.067,y,.111),(.009,.042,.009),"rescue",b=.002)
        trim.box((-.004,sign*.153,-.045),(.061,.105,.146),"nylon",b=.013)
        for row in range(4):
            trim.box((.03,sign*.18,.006-.033*row),(.012,.054,.023),"cordura",b=.003)
        trim.box((.046,sign*.16,-.052),(.028,.029,.098),"braid",b=.007)
        for z in (-.078,-.025):
            trim.box((.063,sign*.16,z),(.009,.023,.024),"strap",b=.003)
    trim.box((.041,0,.073),(.012,.19,.057),"kevlar",b=.005)
    # Three embroidered vertical dashes identify the kit in silhouette.
    for j in range(3):
        trim.box((.05,-.059+.024*j,.073),(.005,.012,.035),"shell",(-.35,0,0),.001)
    for z in (.067,.08):
        trim.box((.05,.046,z),(.005,.053,.005),"strap",b=.001)
    for i in range(3):
        z=.017-i*.035
        for j in range(6):
            y=-.1125+.045*j
            trim.box((.043,y,z),(.012,.041,.024),"nylon",b=.003)
            trim.box((.0495,y,z),(.002,.023,.009),"kevlar",b=.0007)
    trim.box((.043,0,-.108),(.019,.244,.049),"nylon",b=.006)
    for k in (-1,0,1):
        trim.box((.056,.075*k,-.108),(.012,.063,.041),"cordura",b=.004)
        trim.box((.063,.075*k,-.1),(.007,.043,.009),"kevlar",b=.002)
    for mesh in (shell,trim,top):
        mesh.finish(uv=4.)


def tester():
    case = Mesh("Tide Link • chassis")
    glass = Mesh("Pulse display")
    lead = Mesh("Field coil")
    case.box((0,0,0),(.053,.172,.216),"rescue",b=.019)
    case.box((.024,0,0),(.018,.159,.197),"kevlar",b=.007)
    for sign in (-1,1):
        case.box((.013,sign*.08,0),(.059,.02,.14),"nylon",b=.006)
        for h in (-.084,.084):
            case.box((.018,sign*.072,h),(.052,.038,.036),"braid",b=.006)
            case.tube((.04,sign*.071,h),(.05,sign*.071,h),.006,"metal",12,bevel=.001)
    glass.box((.038,0,.027),(.016,.129,.117),"shell",b=.006)
    glass.box((.047,0,.027),(.008,.118,.103),"screen",b=.003)
    for k in range(9):
        glass.box((.0516,-.043+k*.0106,.064),(.001,.007,.005),
                  "phosphor" if k<6 else "edge")
    path = [(-.049,.026),(-.033,.026),(-.019,.047),(-.006,.006),
            (.006,.036),(.016,.026),(.026,.026),(.037,.011),(.048,.026)]
    cord(glass,[(.052,y,z) for y,z in path],.0018,"phosphor")
    for i in range(5):
        glass.box((.052,(i-2)*.019,-.01),(.001,.015,.003),"edge")
    for k in (-1,0,1):
        case.tube((.032,k*.041,-.063),(.043,k*.041,-.063),.015,"edge",24,bevel=.002)
        case.tube((.04,k*.041,-.063),(.048,k*.041,-.063),.011,
                  ("shell","rescue","braid")[k+1],20,bevel=.002)
    case.box((.045,0,-.089),(.004,.08,.006),"phosphor")
    for sign in (-1,1):
        y=sign*.041
        case.tube((0,y,.085),(0,y,.135),.013,"braid",16,bevel=.002)
        case.tube((0,y,.115),(0,y,.124),.014,"metal",16,bevel=.001)
    points=[(0,-.041,.127),(-.002,-.048,.153),(-.002,-.099,.162),
            (-.002,-.145,.14),(-.003,-.165,.098),(-.003,-.165,-.065)]
    cord(lead,points,.006,"braid")
    for i in range(3):
        lead.torus((-.004+.012*i,.15,.043),.069,.006,"braid",(0,math.pi/2,0),48,10)
    cord(lead,[(0,.041,.127),(.004,.05,.158),(.006,.099,.159),
               (.01,.135,.14),(.017,.175,.108)],.006,"braid")
    lead.box((.017,.216,.043),(.046,.019,.05),"rescue",b=.004)
    lead.tube((-.003,-.165,-.039),(-.003,-.165,-.106),.014,"nylon",18,bevel=.003)
    lead.tube((-.003,-.165,-.069),(-.003,-.165,-.081),.015,"rescue",16)
    lead.tube((-.003,-.165,-.1),(-.003,-.165,-.126),.01,"metal",16,bevel=.002)
    for mesh in (case,glass,lead):
        mesh.finish(uv=6.)


def aim(ob, target):
    ob.rotation_euler=(target-ob.location).to_track_quat('-Z','Y').to_euler()


def portrait(name):
    path = f"props/{name}" if name in GEAR else f"weapons/{name}_world"
    bpy.ops.wm.open_mainfile(filepath=str(root / f"blender/{path}.blend"), load_ui=False)
    scene = bpy.context.scene
    scene.frame_set(1)
    bpy.context.view_layer.update()
    meshes = [o for o in scene.objects if o.type=='MESH' and not o.hide_render]
    assert meshes and all(o.data.uv_layers and o.data.materials for o in meshes)
    points = [o.matrix_world @ v.co for o in meshes for v in o.data.vertices]
    # Fit the evaluated profile in camera coordinates rather than making
    # hard-coded assumptions about barrel length and magazine depth.
    camera = obj('Supply camera', bpy.data.cameras.new('Supply portrait'))
    gear = name in GEAR or name in ('pulse','mist')
    direction = Vector((1.,-.32 if gear else -.18,.26 if gear else .177)).normalized()
    tilt = math.radians(-4.0 if gear else -3.2)
    rotation = (-direction).to_track_quat('-Z','Y') @ Quaternion((0,0,1), tilt)
    inverse = rotation.inverted()
    coords = [inverse @ p for p in points]
    lo = Vector([min(v[i] for v in coords) for i in range(3)])
    hi = Vector([max(v[i] for v in coords) for i in range(3)])
    center = rotation @ ((lo+hi)*.5)
    scale = max(hi.x-lo.x, (hi.y-lo.y)*W/H) * 1.096
    camera.data.type = 'ORTHO'
    camera.data.ortho_scale = scale
    camera.data.clip_start = .001
    camera.location = center + 3*direction
    camera.rotation_euler = rotation.to_euler()
    scene.camera = camera
    scene.world=bpy.data.worlds.new('Supply booth')
    scene.world.use_nodes = True
    bg = scene.world.node_tree.nodes['Background']
    bg.inputs[0].default_value=(.34,.48,.61,1.)
    bg.inputs[1].default_value=.75
    # Softbox, fill, backlight along the top rail and a narrow amber bounce.
    for p,col,energy,sx,sy in [
        ((1.2,-.65,1.5),(1.,.95,.86),112,1.2,.67),
        ((.95,1.2,.45),(.49,.72,1.),41,.87,1.1),
        ((-.61,.03,.77),(.52,1.,.95),87,1.4,.22),
        ((.06,-.41,-.78),(1.,.49,.28),16,.76,.21)
    ]:
        light = obj("Diffuser",bpy.data.lights.new("Panel",'AREA'))
        light.location = center + Vector(p)*scale
        light.data.shape = 'RECTANGLE'
        light.data.size = sx * scale
        light.data.size_y = sy * scale
        light.data.energy = energy * scale**2
        light.data.color = col
        aim(light,center)
    scene.render.engine='CYCLES'
    scene.cycles.device='CPU'
    scene.cycles.samples=32
    scene.cycles.max_bounces=3
    scene.cycles.use_denoising=False
    scene.cycles.sample_clamp_indirect=2
    scene.render.film_transparent=True
    scene.render.resolution_x=W
    scene.render.resolution_y=H
    scene.render.resolution_percentage=100
    scene.view_settings.view_transform='AgX'
    scene.view_settings.look='AgX - Medium High Contrast'
    scene.render.image_settings.file_format='PNG'
    scene.render.image_settings.color_mode='RGBA'
    scene.render.image_settings.color_depth='8'
    out = root/'assets/ui/supply'/f'{name}.png'
    out.parent.mkdir(parents=True,exist_ok=True)
    scene.render.filepath = str(out.with_suffix('.new.png'))
    assert bpy.ops.render.render(write_still=True) == {'FINISHED'}
    # Check alpha coverage and empty margins on the encoded image, not
    # Render Result. Do not replace the last good portrait after a failed render.
    png = bpy.data.images.load(scene.render.filepath, check_existing=False)
    assert tuple(png.size)==(W,H) and png.channels==4
    alpha = png.pixels[:][3::4]
    active = [i for i,a in enumerate(alpha) if a>.35]
    assert len(active)>W*H*.025, (name,len(active))
    assert all(3<=i%W<W-3 and 3<=i//W<H-3 for i in active),f'{name} cut off'
    bpy.data.images.remove(png)
    Path(scene.render.filepath).replace(out)
    print('SUPPLY', name, len(meshes),'meshes',len(points),'vertices',len(active),'occupied pixels')


if __name__=='__main__':
    for key,build in (('carrier',carrier),('tester',tester)):
        if '--rebuild-props' in sys.argv or not (root/'blender/props'/f'{key}.blend').exists():
            reset()
            materials()
            build()
            save('props/'+key)
    for key in WEAPONS+GEAR:
        portrait(key)
