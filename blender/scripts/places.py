"""Author named areas in Blender and export a presentation-only arena layer.

Coordinates below are engine X, Z metres (on the plan, right and down).
Larger sectors cover the arena. Smaller rectangles win for local landmarks.
On subsequent in-place runs the edited Blender objects take precedence.
"""
from pathlib import Path
import sys

import bpy

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/blender_addon'))
import tide_bridge


def sectors(xs, zs, rows):
    assert len(rows) == len(zs)-1 and all(len(row) == len(xs)-1 for row in rows)
    return [(name, xs[x], zs[z], xs[x+1], zs[z+1])
            for z, row in enumerate(rows) for x, name in enumerate(row)]


CALDERA = sectors([-31, -17.5, -6.5, 6.5, 17.5, 31], [-34, -22, -8, 8, 22, 34], [
    ['Западный док', 'Север · A', 'Северный двор', 'Север · B', 'Восточный док'],
    ['Каналы A', 'Север · A', 'Северный коридор', 'Север · B', 'Каналы B'],
    ['Залив A', 'Перемычка A', 'Центр', 'Перемычка B', 'Залив B'],
    ['Западный проход', 'Юг · A', 'Южный коридор', 'Юг · B', 'Восточный проход'],
    ['Грузовые ворота', 'Юг · A', 'Южный двор', 'Юг · B', 'Портовые ворота'],
]) + [
    ('A · Водозабор', -30, -10, -17.6, 0),
    ('A · Северные ступени', -28, -12.66, -19.6, -10),
    ('A · Южные ступени', -28, 0, -19.6, 2.66),
    ('A · Стремянка', -17.59, -6.4, -16.5, -3.6),
    ('B · Ретранслятор', 17, -10, 30, 0),
    ('Навес A', -28.1, 10.3, -17.9, 13.7),
    ('Навес B', 17.9, 10.3, 28.1, 13.7),
    ('Красный щит', -5.9, -9.55, 2.3, -6.4),
    ('Синий щит', -2.3, 4.4, 5.9, 7.55),
]

FJELL = sectors([-30, -19, -6, 7, 19, 30], [-31, -14.5, -7, 7, 13.85], [
    ['Ледник', 'Северный склад', 'Северная гряда', 'Обход радара', 'Верхний лес'],
    ['Пандус', 'Склад A', 'Вход на A', 'Корпус A', 'Северные ворота'],
    ['Грузовой двор', 'Погрузка', 'Центр', 'Диспетчерская', 'Восточный корпус'],
    ['Нижние ворота', 'Склад B', 'Вход на B', 'Корпус B', 'Южные ворота'],
]) + sectors([-30, -18, -4.5, 14.5, 21, 30], [13.85, 31], [
    ['Склон', 'Ангар', 'Нижняя станция', 'Канатная дорога', 'Нижний лес'],
]) + [
    ('A · Радар', -2, -26.5, 11.5, -14.5),
    ('A · Западный марш', -5.36, -24.275, -2, -16.725),
    ('A · Восточный марш', 11.5, -24.275, 14.86, -16.725),
    ('A · Прямой марш', 2.775, -14.5, 6.425, -11.14),
    ('A · Стремянка', 2.25, -27.9, 4.75, -26.5),
    ('B · Терминал', -4.5, 13.85, 14.5, 27.45),
    ('Галерея A', .525, -6.625, 7.675, -3.175),
    ('Галерея B', -7.42, 9.7, -1.42, 13.2),
]

PLANS = {'caldera': CALDERA, 'fjell': FJELL}


def install(scene, name):
    existing = any(tide_bridge.role(o) == 'places' for o in scene.objects)
    if not existing:
        layer = bpy.data.collections.new('Tide · Названия участков')
        scene.collection.children.link(layer)
        for i, (label, x1, z1, x2, z2) in enumerate(PLANS[name]):
            obj = bpy.data.objects.new(label, None)
            layer.objects.link(obj)
            obj.location = ((x1+x2)*.5, -(z1+z2)*.5, 1.5)
            obj.scale = ((x2-x1)*.5, (z2-z1)*.5, 1.5)
            obj.empty_display_type = 'CUBE'
            obj.empty_display_size = 1.
            obj.hide_render = True
            obj.show_name = True
            obj['tide_role'] = 'places'
            obj['tide_order'] = i
            obj['tide_place'] = label
        bpy.context.view_layer.update()
        for obj in layer.objects:
            obj.hide_set(True)
    count = tide_bridge.export_places(scene, ROOT / 'assets/maps' / (name+'.places.json'))
    print(name, count, 'named regions')
    return not existing


if __name__ == '__main__':
    bpy.context.preferences.filepaths.save_version = 0
    for arena in PLANS:
        path = ROOT / 'blender/maps' / (arena+'.blend')
        bpy.ops.wm.open_mainfile(filepath=str(path))
        if install(bpy.context.scene, arena):
            bpy.ops.wm.save_as_mainfile(filepath=str(path), compress=True)
