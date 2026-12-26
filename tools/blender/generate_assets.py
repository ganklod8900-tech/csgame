"""Run with Blender 4.3+, -- followed by build targets and optional preview."""
from pathlib import Path
import os, sys
root=Path(__file__).resolve().parents[2]
os.chdir(root)
sys.path.insert(0,str(root/'blender/scripts'))
args=sys.argv[sys.argv.index('--')+1:] if '--' in sys.argv else []
def wants(name): return not args or name in args or 'all' in args
if wants('fjell-blockout'):
    import fjell
    fjell.blockout()
if wants('fjell'):
    import fjell_detail
    fjell_detail.build()
if 'fjell-preview' in args:
    from preview import preview
    preview('maps/fjell','fjell-air',(-53.5,-40.,48.),(0,0,2.3),35,
            film=(1376,860),samples=48,is_map=True,frame=48)
if wants('slipway'):
    import slipway
    slipway.build()
if wants('greybox') or wants('map'):
    import caldera
    if wants('greybox'):caldera.build(False)
    if wants('map'):caldera.build(True)
if 'map-preview' in args or 'map-spawn' in args:
    from preview import preview
    preview('maps/caldera','caldera-spawn',(0,-28,1.6),(0,0,4.7),18,film=(1280,720),samples=96,is_map=True)
if 'map-preview' in args or 'map-air' in args:
    from preview import preview
    preview('maps/caldera','caldera-air',(-47,-73,67),(0,0,2.7),39,film=(1376,860),samples=96,is_map=True)
if 'harbour-preview' in args:
    from preview import preview
    preview('maps/caldera','caldera-14',(-53.5,1.4,4.8),(-42.2,-8.,-.65),36,
            film=(1280,720),samples=64,is_map=True,frame=20)
if wants('weapons') or any(x in args for x in ('rifle','pistol','viewmodels')):
    import arsenal
    items=[1] if 'pistol' in args else [0] if 'rifle' in args else range(len(arsenal.names))
    variants=[(True,True)]
    if 'viewmodels' not in args or wants('weapons'):
        variants.extend([(False,True),(False,False)])
    for index in items:
        for fp,hi in variants:arsenal.build(index,fp,hi)
if 'world-reloads' in args and not wants('weapons'):
    import arsenal
    for index in range(5):
        for hi in [True,False]:
            arsenal.build(index,False,hi)
if 'rifle-preview' in args:
    from preview import preview
    preview('weapons/rift_world','rift',(-1.33,-.55,.5),(0,.14,-.042),orth=1.1,samples=10)
if wants('textures'):
    import surfaces
    surfaces.build()
if wants('textures') or 'lightmap' in args:
    import surfaces
    surfaces.bake()
if wants('textures') or 'fjell-light' in args or 'fjell' in args:
    import surfaces
    surfaces.bake('fjell')
if wants('textures') or 'sky' in args:
    import clouds
    clouds.build()
if wants('props'):
    import props
    props.build()
if wants('link') or wants('props'):
    import link
    link.build(True)
    link.build(False)
if 'link-preview' in args:
    from preview import preview
    preview('props/link','link-panel',(.151,-.72,.123),(.005,0,-.005),47,film=(1152,648),samples=24,frame=54)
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
