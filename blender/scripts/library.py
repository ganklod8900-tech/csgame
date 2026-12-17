"""Editable Blender action library. Rebuilt from the exact NLA sources."""
from kit import *
from arsenal import names

def build():
    reset()
    count=0
    for group,model in [('characters','sounder')]+[('weapons',w) for w in names]:
        source=root/'blender'/group/(model+'.blend')
        with bpy.data.libraries.load(str(source),link=False) as (src,dst):
            labels=list(src.actions)
            dst.actions=labels[:]
        for name,action in zip(labels,dst.actions):
            if not action:continue
            action.name=model+' / '+name
            action.use_fake_user=True
            action.asset_mark()
            action.asset_data.description='Tide | '+model+' | '+name
            action.asset_data.tags.new(model)
            action.asset_data.tags.new(group)
            count+=1
    ensure=count>=100
    if not ensure:raise ValueError('Run weapons and operators first')
    print('ACTION LIBRARY',count)
    save('animations/poses')
