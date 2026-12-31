"""Tide Bridge. Blender 4.3+ single file add-on, no pip dependencies."""
bl_info = {
    "name": "Tide Bridge", "author": "Breakwater", "version": (1, 2, 0),
    "blender": (4, 3, 0), "category": "Import-Export",
    "location": "View3D > Sidebar > Tide",
    "description": "Export game-ready glTF and semantic maps for Tide",
}
import bpy
from bpy.app.handlers import persistent
from bpy.props import StringProperty, BoolProperty, EnumProperty, IntProperty, FloatVectorProperty
from mathutils import Vector
from math import isfinite, atan2
from pathlib import Path
from contextlib import contextmanager
import os
import json
import re
import struct
import tempfile

ROLES = {
    'visual':'Модель', 'collision':'Коллизия', 'spawns':'Старт игрока',
    'sites':'Зона реле', 'lights':'Лампа', 'cover':'Укрытие',
    'targets':'Мишень', 'ladders':'Лестница', 'props':'Разрушаемый объект',
    'places':'Название участка', 'navigation':'Навигация',
}
SURFACES = ('Stone', 'Wood', 'Metal', 'Glass')
MARKERS = ('spawns','sites','lights','cover','targets','ladders','props')
BUSY = False
AUTO = False
LAST = ""


def role(obj):
    return obj.get("tide_role", "visual")


def point(v):
    # Signed zero serializes differently and changes the game fingerprint.
    return [round(component, 4) or 0.0 for component in (v[0], v[2], -v[1])]


def bounds(obj):
    corners = [obj.matrix_world @ Vector(p) for p in obj.bound_box]
    lo = Vector([min(p[i] for p in corners) for i in range(3)])
    hi = Vector([max(p[i] for p in corners) for i in range(3)])
    return point((lo+hi)*.5), list(map(abs,point(hi-lo)))


def natural_key(obj):
    seq = re.search(r'(\d+)$', obj.name)
    return (obj.get('tide_order',int(seq.group(1)) if seq else 1000000),obj.name)


def ensure(condition, message):
    if not condition:
        raise ValueError(message)


def places(scene):
    """Optional presentation layer. Never alters gameplay JSON or replay fingerprints."""
    result = []
    seen = set()
    for obj in sorted((o for o in scene.objects if role(o)=='places'), key=natural_key):
        ensure(obj.type=='EMPTY' and obj.empty_display_type=='CUBE',
               f'{obj.name} — для участка нужен куб Empty')
        m = obj.matrix_world
        ensure(all(isfinite(v) for row in m for v in row) and
               all(abs(m[i][j]) < 1e-5 for i in range(3) for j in range(3) if i != j),
               f'{obj.name} — выровняйте участок по осям')
        name = obj.get('tide_place','')
        ensure(isinstance(name,str) and name == name.strip() and name.isprintable() and 1 <= len(name) <= 20,
               f'{obj.name} — укажите название длиной до 20 символов')
        x, y = m.translation[:2]
        dx, dy = (abs(m[i][i])*obj.empty_display_size for i in range(2))
        ensure(min(dx,dy)>=.125 and max(abs(x)+dx,abs(y)+dy)<=4096,
               f'{obj.name} — проверьте размер участка')
        rectangle = tuple(round(v,4) or 0.0 for v in (x-dx,-y-dy,x+dx,-y+dy))
        ensure(rectangle not in seen, f'{obj.name} — границы участка повторяются')
        seen.add(rectangle)
        result.append(dict(name=name, min=rectangle[:2], max=rectangle[2:]))
    ensure(len(result)<=256, 'На карте допускается до 256 участков')
    return result


def export_places(scene, path):
    labels = places(scene)
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    payload = json.dumps(labels, ensure_ascii=False, indent=2, allow_nan=False) + '\n'
    with tempfile.TemporaryDirectory(dir=path.parent) as folder:
        tmp = Path(folder) / path.name
        tmp.write_text(payload,encoding='utf8')
        os.replace(tmp,path)
    return len(labels)

def import_navigation(scene,path):
    nav=json.loads(Path(path).read_text(encoding='utf8'))
    width, depth=nav['width'], nav['depth']
    ensure(0<width*depth<=4200000 and len(nav['heights'])==width*depth==len(nav['edges']),"Неверные данные навигации")
    faces=[]; verts=[]
    for i, edges in enumerate(nav['edges']):
        if not edges:
            continue
        x=((i%width)-width*.5)*.5
        y=(depth*.5-i//width)*.5
        z=nav['heights'][i]*.01+.022
        k=len(verts)
        verts.extend(((x,y,z),(x,y-.5,z),(x+.5,y-.5,z),(x+.5,y,z)))
        faces.append((k,k+1,k+2,k+3))
    mesh=bpy.data.meshes.new('Walkable')
    mesh.from_pydata(verts,[],faces)
    mesh.update()
    for o in list(scene.objects):
        if role(o)=='navigation':
            bpy.data.objects.remove(o,do_unlink=True)
    o=bpy.data.objects.new('NAV_Tide',mesh)
    scene.collection.objects.link(o)
    o['tide_role']='navigation'
    o.hide_render=True
    o.display_type='WIRE'
    o.show_in_front=True
    o.color=(.04,.96,.63,1.)
    o.hide_set(True)
    return len(faces)


def map_export(scene):
    return scene.tide_kind=='MAP' or (scene.tide_kind=='AUTO' and
        (scene.get('tide_practice',False) or any(role(o)=='sites' for o in scene.objects)))


def gameplay(scene):
    """Read game data from current transforms, independent of editor visibility."""
    data = dict(name=scene.get('tide_label',scene.name),
                bounds=list(scene.get('tide_bounds',(30.,33.))), solids=[])
    data.update({k:[] for k in MARKERS})
    for obj in sorted(scene.objects,key=natural_key):
        tag=role(obj)
        p=point(obj.matrix_world.translation)
        if tag=='collision':
            c, size=bounds(obj)
            # A Tide solid is an axis-aligned box. Reject silent rotated AABBs.
            for axis in obj.matrix_world.to_3x3().col:
                ensure(max(map(abs,axis.normalized()))>.99999,f"Оси коллизии повёрнуты — {obj.name}")
            ensure(min(size)>0 and len(obj.data.vertices)==8,f"Коллизия должна быть отдельным параллелепипедом — {obj.name}")
            surface=obj.get('tide_surface','Stone')
            ensure(surface in SURFACES,"Неизвестный тип поверхности")
            data['solids'].append(dict(center=c,size=size,surface=surface))
        elif tag=='spawns':
            forward=obj.matrix_world.to_quaternion() @ Vector((0,1,0))
            side=int(obj.get('side',0))
            ensure(side in (0,1) and abs(forward.z)<.01,"Проверьте команду и наклон старта")
            data[tag].append(dict(center=p,side=side,yaw=round(atan2(forward.x,forward.y),6) or 0.0))
        elif tag=='sites':
            radius=float(obj.get('radius',4.6))
            ensure(0<radius<100,"Проверьте радиус игровой зоны")
            data[tag].append(dict(center=p,radius=radius))
        elif tag=='ladders':
            h=float(obj.get('height',2.))
            ensure(0<h<=64,"Проверьте высоту лестницы")
            data[tag].append(dict(center=p,height=h))
        elif tag=='lights':
            radius=float(obj.get('radius',5.))
            color=list(obj.get('color',(1.,1.,1.)))
            if obj.type=='LIGHT':
                color=[round(c*obj.data.energy/100.,5) for c in obj.data.color]
                if obj.data.use_custom_distance:
                    radius=round(obj.data.cutoff_distance,4)
            ensure(0<radius<512 and len(color)==3 and min(color)>=0,"Проверьте параметры лампы")
            data[tag].append(dict(center=p,color=color,radius=radius))
        elif tag in MARKERS:
            data[tag].append(p)
    ensure(len(data['props'])<=32,"Допускается до 32 разрушаемых объектов")
    ensure(data['solids'],"Нужна геометрия коллизий")
    ensure(len(data['targets'])<=256,"Слишком много мишеней")
    if scene.get('tide_practice',False):
        ensure(len(data['spawns'])==1 and data['spawns'][0]['side']==0,
               "Для Slipway нужен один старт первого отряда")
        ensure(len(data['targets'])==5 and not data['sites'] and not data['props'],
               "Для Slipway задайте пять мишеней без зон реле и разрушаемых объектов")
    else:
        ensure(len(data['sites'])==2,"Карта должна содержать две зоны реле")
        for side in (0,1):
            ensure(sum(p['side']==side for p in data['spawns'])>=5,'Нужно минимум пять стартов каждой команды')
    return data


def inspect(scene,limit=250000):
    warnings=[]; count=0
    ensure(scene.unit_settings.system=='NONE' or abs(scene.unit_settings.scale_length-1)<1e-6,"Настройте единицу длины в один метр")
    for obj in scene.objects:
        ensure(all(isfinite(v) for row in obj.matrix_world for v in row),f'Некорректная матрица {obj.name}')
        if obj.type!='MESH' or role(obj)=='navigation':
            continue
        scale=obj.matrix_world.to_scale()
        ensure(min(map(abs,scale))>1e-6,f'Нулевой масштаб {obj.name}')
        if max(abs(v-1) for v in scale)>1e-4:
            warnings.append(f'{obj.name} — неприменённый масштаб')
        mesh=obj.data
        ensure(len(mesh.vertices)>2 and len(mesh.polygons),f'Пустая геометрия {obj.name}')
        ensure(all(isfinite(v) for p in mesh.vertices for v in p.co),f'Недопустимые координаты {obj.name}')
        if role(obj)=='visual':
            if not mesh.uv_layers:
                warnings.append(f'{obj.name} — нет UV')
            if not mesh.materials:
                warnings.append(f'{obj.name} — нет материала')
            if any(p.area<1e-12 for p in mesh.polygons):
                warnings.append(f'{obj.name} — вырожденные грани')
            count+=sum(p.loop_total-2 for p in mesh.polygons)
    ensure(count>0,"Нет визуальной модели")
    if count>limit:
        warnings.append(f'Бюджет треугольников {limit} превышен')
    return count,warnings


@contextmanager
def visibility(scene,lod):
    old=[]
    try:
        for o in scene.objects:
            if role(o)!='visual' or ('tide_lod' in o and int(o['tide_lod'])!=lod):
                old.append((o,o.hide_render))
                o.hide_render=True
        yield
    finally:
        for o,v in old:
            o.hide_render=v


def painted_vertices(doc):
    """Count colours in the exported primitives, including split corners."""
    accessors=doc.get('accessors',[])
    count=0
    for mesh in doc['meshes']:
        for prim in mesh['primitives']:
            attrs=prim['attributes']
            if 'COLOR_0' not in attrs:
                continue
            for name in ('POSITION','COLOR_0'):
                index=attrs.get(name)
                ensure(type(index) is int and 0<=index<len(accessors), f'Некорректное поле {name}')
            pos=accessors[attrs['POSITION']]
            col=accessors[attrs['COLOR_0']]
            ensure(col['count']==pos['count'] and col['count']>0,'Число цветов и вершин различается')
            kind=col['componentType']
            normalized=col.get('normalized',False)
            valid=(kind==5126 and not normalized) or (kind in (5121,5123) and normalized)
            ensure(valid and col['type'] in ('VEC3','VEC4'),'Неизвестный формат COLOR_0')
            count+=col['count']
    return count


def gltf_summary(path):
    with path.open('rb') as f:
        magic,version,size,length,tag=struct.unpack('<4sIII4s',f.read(20))
        ensure(magic==b'glTF' and version==2 and size==path.stat().st_size and tag==b'JSON','Ошибка заголовка GLB')
        doc=json.loads(f.read(length))
    ensure(doc.get('meshes'),'В GLB нет сеток')
    return dict(meshes=len(doc['meshes']), skins=len(doc.get('skins',[])),
                painted_vertices=painted_vertices(doc),
                animations=[x.get('name','') for x in doc.get('animations',[])],
                materials=[dict(name=m.get('name',''),pbr=m.get('pbrMetallicRoughness',{}))
                           for m in doc.get('materials',[])])


def stem(scene):
    name=getattr(scene,'tide_name','').strip() or Path(bpy.data.filepath).stem
    ensure(re.fullmatch('[a-zA-Z0-9_-]{1,64}',name),'Задайте имя файла латинскими буквами или цифрами')
    return name


def root_dir(scene):
    if getattr(scene,'tide_root',''):
        return Path(bpy.path.abspath(scene.tide_root)).expanduser().resolve()
    for p in Path(bpy.data.filepath).parents:
        if (p/'assets').is_dir() and (p/'Cargo.toml').is_file():
            return p/'assets'
    raise ValueError("Выберите каталог игровых ресурсов assets")


def export_asset(context):
    global BUSY
    ensure(not BUSY,'Уже идёт экспорт')
    s=context.scene
    ensure(context.mode=='OBJECT','Выйдите из режима редактирования')
    context.view_layer.update()
    count,warnings=inspect(s,s.tide_budget)
    name=stem(s)
    is_map=map_export(s)
    folder=root_dir(s)/('maps' if is_map else 'animations' if s.tide_kind=='ANIM' else 'models')
    data=gameplay(s) if is_map else None
    folder.mkdir(exist_ok=True, parents=True)
    lods={0} if is_map else {0}|{o['tide_lod'] for o in s.objects if role(o)=='visual' and o.get('tide_lod',0)>0}
    reports=[]
    BUSY=True
    try:
        with tempfile.TemporaryDirectory(dir=folder) as tmp:
            temp=Path(tmp)
            for lod in sorted(lods):
                key=name if lod==0 else name.removesuffix('_world')+'_lod'
                if lod>1:
                    key+=str(lod)
                glb=temp/(key+'.glb')
                with visibility(s,lod):
                    result=bpy.ops.export_scene.gltf(
                        filepath=str(glb),export_format='GLB',
                        use_renderable=True, use_selection=s.tide_selection and not is_map,
                        export_texcoords=True,export_normals=True, export_yup=True, export_materials='EXPORT',
                        export_extras=True, export_skins=True, export_animations=not is_map,
                        export_animation_mode='NLA_TRACKS',export_force_sampling=True,
                        export_frame_range=False,export_vertex_color='ACTIVE')
                ensure('FINISHED' in result,"Экспорт glTF прерван")
                report=gltf_summary(glb)
                if s.tide_kind=='ANIM':
                    ensure(report['animations'],'Проверьте наличие дорожек NLA')
                report.update(id=key,lod=lod,source_triangles=count,warnings=warnings)
                reports.append(report)
            if is_map:
                (temp/(name+'.json')).write_text(json.dumps(data,indent=1,allow_nan=False),encoding='utf8')
                if any(role(o)=='places' for o in s.objects) or (folder/(name+'.places.json')).exists():
                    export_places(s,temp/(name+'.places.json'))
            (temp/(name+'.tide.json')).write_text(json.dumps(reports,indent=1,ensure_ascii=False),encoding='utf8')
            for asset in sorted(temp.iterdir(),key=lambda p:p.suffix=='.glb'):
                os.replace(asset,folder/asset.name)
    finally:
        BUSY=False
    print('TIDE',folder,name,count,warnings,flush=True)
    return reports


class TIDE_OT_Validate(bpy.types.Operator):
    bl_idname='tide.validate'
    bl_label='Проверить сцену'

    def execute(self,context):
        try:
            count,warnings=inspect(context.scene,context.scene.tide_budget)
            if map_export(context.scene):
                gameplay(context.scene)
                places(context.scene)
            for w in warnings:
                self.report({'WARNING'},w)
            self.report({'INFO'},f'{count} треугольников, предупреждений {len(warnings)}')
            return {'FINISHED'}
        except Exception as exc:
            self.report({'ERROR'},str(exc))
            return {'CANCELLED'}


class TIDE_OT_Export(bpy.types.Operator):
    bl_idname='tide.export'
    bl_label='Экспортировать'

    def execute(self,context):
        try:
            result=export_asset(context)
            self.report({'INFO'},'Обновлено — '+', '.join(r['id'] for r in result))
            return {'FINISHED'}
        except Exception as exc:
            self.report({'ERROR'},str(exc))
            return {'CANCELLED'}


class TIDE_OT_Places(bpy.types.Operator):
    bl_idname='tide.export_places'
    bl_label='Экспортировать названия участков'

    def execute(self,context):
        scene = context.scene
        try:
            ensure(map_export(scene), 'Откройте сцену карты')
            context.view_layer.update()
            count = export_places(scene, root_dir(scene)/'maps'/(stem(scene)+'.places.json'))
            self.report({'INFO'},f'Участков экспортировано — {count}')
            return {'FINISHED'}
        except Exception as error:
            self.report({'ERROR'},str(error))
            return {'CANCELLED'}


def tag_object(scene,obj,tag):
    obj['tide_role']=tag
    obj.hide_render=tag!='visual'
    if tag=='collision':
        obj['tide_surface']=scene.tide_surface
        obj.display_type='WIRE'
    elif tag=='visual':
        obj.display_type='TEXTURED'
        obj['tide_lod']=scene.tide_lod
    else:
        obj['tide_order']=max([other.get('tide_order',-1) for other in scene.objects if role(other)==tag]+[-1])+1
        if tag=='spawns':
            obj['side']=scene.tide_side
        elif tag=='places':
            obj.empty_display_type='CUBE'
            obj.empty_display_size=1.
            obj['tide_place']=obj.get('tide_place','Новый участок')
            obj.show_name=True
        elif tag=='sites':
            obj['radius']=4.6
            if obj.type=='EMPTY':
                obj.empty_display_type='CIRCLE'
                obj.empty_display_size=4.6
        elif tag=='ladders':
            obj['height']=2.
        elif tag=='lights':
            obj['radius']=4.
            obj['color']=[1.,.84,.65]
    return obj


class TIDE_OT_Mark(bpy.types.Operator):
    bl_idname='tide.mark'
    bl_label='Назначить выбранным'
    bl_options={'REGISTER','UNDO'}

    def execute(self,context):
        s=context.scene
        objs=context.selected_objects
        if not objs:
            self.report({'ERROR'},'Выберите объекты')
            return {'CANCELLED'}
        if s.tide_role=='places' and any(o.type!='EMPTY' for o in objs):
            self.report({'ERROR'},'Выберите Empty или создайте участок у курсора')
            return {'CANCELLED'}
        if s.tide_role=='collision' and any(o.type!='MESH' or len(o.data.vertices)!=8 for o in objs):
            self.report({'ERROR'},'Выберите отдельные коробки или создайте коллайдер по границам')
            return {'CANCELLED'}
        for o in objs:
            tag_object(s,o,s.tide_role)
        return {'FINISHED'}


class TIDE_OT_Create(bpy.types.Operator):
    bl_idname='tide.create'
    bl_label='Создать маркер у курсора'
    bl_options={'REGISTER','UNDO'}

    def execute(self,context):
        s=context.scene
        tag=s.tide_role
        if tag=='visual':
            self.report({'ERROR'},'Выберите роль игрового объекта')
            return {'CANCELLED'}
        if tag=='collision':
            old=context.object
            c=s.cursor.location.copy()
            size=Vector((1.,1.,1.))
            if old and old.type=='MESH':
                p,d=bounds(old)
                c=Vector((p[0],-p[2],p[1]))
                size=Vector((d[0],d[2],d[1]))
            bpy.ops.mesh.primitive_cube_add(size=1.,location=c)
            context.object.dimensions=size
            bpy.ops.object.transform_apply(location=False,rotation=False,scale=True)
        elif tag=='lights':
            bpy.ops.object.light_add(type='POINT',location=s.cursor.location)
            context.object.data.energy=100.
            context.object.data.use_custom_distance=True
            context.object.data.cutoff_distance=4.
        elif tag=='places':
            bpy.ops.object.empty_add(type='CUBE',radius=1.,location=s.cursor.location)
            context.object.scale=(3.,3.,1.)
        else:
            bpy.ops.object.empty_add(type='ARROWS' if tag=='spawns' else 'SPHERE',radius=.32,location=s.cursor.location)
        o=tag_object(s,context.object,tag)
        o.name='Tide_'+tag
        return {'FINISHED'}


class TIDE_OT_Nav(bpy.types.Operator):
    bl_idname='tide.load_nav'
    bl_label='Показать сетку .nav'
    bl_options={'REGISTER','UNDO'}

    def execute(self,context):
        try:
            s=context.scene
            count=import_navigation(s,root_dir(s)/'maps'/(stem(s)+'.nav'))
            context.view_layer.update()
            next(o for o in s.objects if role(o)=='navigation').hide_set(False)
            self.report({'INFO'},f'{count} доступных ячеек')
            return {'FINISHED'}
        except Exception as exc:
            self.report({'ERROR'},str(exc))
            return {'CANCELLED'}


class TIDE_OT_Auto(bpy.types.Operator):
    bl_idname='tide.auto'
    bl_label='Автоэкспорт при сохранении'

    def execute(self,context):
        global AUTO,LAST
        AUTO=not AUTO
        LAST=''
        return {'FINISHED'}


@persistent
def on_load(_):
    global AUTO,LAST
    AUTO=False
    LAST=''


@persistent
def on_save(_):
    global LAST
    if not AUTO or BUSY:
        return
    try:
        result=export_asset(bpy.context)
        LAST='Обновлено '+result[0]['id']
    except Exception as exc:
        LAST='Ошибка '+str(exc)
        print(LAST,flush=True)


class TIDE_PT_Bridge(bpy.types.Panel):
    bl_space_type='VIEW_3D'
    bl_region_type='UI'
    bl_category='Tide'
    bl_label='Tide  /  Breakwater'

    def draw(self,context):
        s=context.scene
        layout=self.layout
        layout.prop(s,'tide_root')
        layout.prop(s,'tide_kind')
        if s.tide_kind in ('AUTO','MAP'):
            layout.prop(s,'tide_practice')
        layout.prop(s,'tide_name')
        layout.prop(s,'tide_selection')
        layout.prop(s,'tide_budget')
        for key in ['tide_label','tide_bounds']:
            if key in s:
                layout.prop(s,f'["{key}"]',text={'tide_label':'Карта','tide_bounds':'Границы'}[key])
        group=layout.box()
        group.label(text="Игровые данные")
        group.prop(s,'tide_role')
        if s.tide_role=='collision':
            group.prop(s,'tide_surface')
        elif s.tide_role=='spawns':
            group.prop(s,'tide_side')
        elif s.tide_role=='visual':
            group.prop(s,'tide_lod')
        if s.tide_role!='visual':
            group.operator('tide.create',text='Коллайдер по границам' if s.tide_role=='collision' else 'Создать у курсора')
        group.operator('tide.mark')
        o=context.object
        if o:
            group.label(text=ROLES.get(role(o),'?')+'  /  '+o.name)
            for k,label in {'side':'Отряд','tide_order':'Порядок','tide_place':'Название','radius':'Радиус','height':'Высота','tide_lod':'LOD'}.items():
                if k in o and not (o.type=='LIGHT' and k=='radius'):
                    group.prop(o,f'["{k}"]',text=label)
            if role(o)=='lights':
                if o.type=='LIGHT':
                    group.prop(o.data,'color')
                    group.prop(o.data,'energy')
                    group.prop(o.data,'cutoff_distance')
                else:
                    group.prop(o,'["color"]',text='RGB')
            if role(o)=='collision':
                group.label(text=o.get('tide_surface','Stone'))
        layout.operator('tide.load_nav')
        if map_export(s):
            layout.operator('tide.export_places')
        layout.operator('tide.validate')
        layout.operator('tide.export',icon='EXPORT')
        layout.operator('tide.auto',depress=AUTO)
        if LAST:
            layout.label(text=LAST)


CLASSES=(TIDE_OT_Validate,TIDE_OT_Export,TIDE_OT_Places,TIDE_OT_Mark,TIDE_OT_Create,TIDE_OT_Nav,TIDE_OT_Auto,TIDE_PT_Bridge)
PROPS=('root','practice','kind','name','selection','budget','role','surface','side','lod')


def register():
    for cls in CLASSES:
        bpy.utils.register_class(cls)
    s=bpy.types.Scene
    s.tide_root=StringProperty(name='assets',subtype='DIR_PATH')
    s.tide_kind=EnumProperty(name='Экспорт',items=[(k,v,'') for k,v in [('AUTO','Авто'),('MAP','Карта'),('MODEL','Модель'),('ANIM','Анимации')]])
    s.tide_name=StringProperty(name='Имя файла',description='По умолчанию совпадает с именем .blend')
    s.tide_practice=BoolProperty(name='Учебный причал Slipway')
    s.tide_selection=BoolProperty(name='Только выделенные модели')
    s.tide_budget=IntProperty(name='Бюджет',min=1,max=5000000,default=250000)
    s.tide_role=EnumProperty(name='Роль',items=[(k,v,'') for k,v in ROLES.items() if k!='navigation'])
    s.tide_surface=EnumProperty(name='Поверхность',items=[(k,k,'') for k in SURFACES])
    s.tide_side=IntProperty(name='Отряд',min=0,max=1)
    s.tide_lod=IntProperty(name='LOD',min=0,max=1)
    bpy.app.handlers.save_post.append(on_save)
    bpy.app.handlers.load_pre.append(on_load)


def unregister():
    for seq,fn in [(bpy.app.handlers.save_post,on_save),(bpy.app.handlers.load_pre,on_load)]:
        if fn in seq:
            seq.remove(fn)
    for key in PROPS:
        delattr(bpy.types.Scene,'tide_'+key)
    for cls in reversed(CLASSES):
        bpy.utils.unregister_class(cls)
    on_load(None)


if __name__=='__main__':
    register()
