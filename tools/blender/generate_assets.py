"""Run with Blender 4.3+, -- followed by build targets and optional preview."""
from pathlib import Path
import os, sys
root=Path(__file__).resolve().parents[2]
os.chdir(root)
sys.path.insert(0,str(root/'blender/scripts'))
args=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
def wants(name): return not args or name in args or 'all' in args
if wants('greybox') or wants('map'):
    import caldera
    if wants('greybox'):caldera.build(False)
    if wants('map'):caldera.build(True)
if 'map-preview' in args:
    from preview import preview
    preview('maps/caldera','caldera-spawn',(0,-28,1.6),(0,0,4.7),18,is_map=True)
    preview('maps/caldera','caldera-air',(-42,-65,61),(0,0,1),41,is_map=True)
if wants('weapons') or 'rifle' in args or 'pistol' in args:
    import arsenal
    items=[1] if 'pistol' in args else [0] if 'rifle' in args else range(len(arsenal.names))
    for index in items:
        for fp,hi in [(True,True),(False,True),(False,False)]:arsenal.build(index,fp,hi)
if 'rifle-preview' in args:
    from preview import preview
    preview('weapons/rift_world','rift',(-1.33,-.55,.5),(0,.14,-.042),orth=1.1,samples=10)
if wants('textures'):
    import surfaces
    surfaces.build()
if wants('textures') or 'lightmap' in args:
    import surfaces
    surfaces.bake()
if wants('textures') or 'sky' in args:
    import clouds
    clouds.build()
if wants('props'):
    import props
    props.build()
if wants('operators'):
    import operators
    operators.build()
if 'operator-preview' in args:
    from preview import preview
    for name,x,gun,action,f in [('sounder',-2.85,'rift','Walk',14),('cinder',3.33,'flux','Strafe.L',9)]:
        preview('characters/'+name,name,(x,4.,2.04),(0,.08,.926),orth=2.16,
                film=(768,960),samples=28,kit=(gun,action),frame=f)

if wants('effects'):
    import effects
    effects.build()
if wants('library'):
    import library
    library.build()
