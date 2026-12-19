# Разработка Breakwater

Работайте в каталоге с Cargo.toml и Cargo.lock. Для запуска игры достаточно файлов из assets и собранных программ. Blender нужен для работы с исходными сценами. Python-скрипты запускают внешние программы или исполняются внутри Blender. Никакой Python-код не загружается игровым сервером.

## Окружение

На Windows 10/11 x64 установите Rust stable, Visual Studio Build Tools с компилятором C++ и Windows SDK. В Linux нужны системный компоновщик, pkg-config и заголовки ALSA. Для оконного клиента в Linux нужны X11, libasound и рабочий Vulkan ICD. Официальные имена пакетов различаются по дистрибутивам. На Debian и Ubuntu для сборки подходят build-essential, pkg-config и libasound2-dev. Для запуска установите драйвер производителя GPU.

Проверенная конфигурация разработки использует Rust 1.100.1, Cargo.lock, Python 3 и Blender 4.3.2. В Cargo.toml указана редакция 2024. Набор библиотек зафиксирован в Cargo.lock. Перед обновлением проверяйте минимальную версию Rust, совместимость wgpu с egui-wgpu и вывод `cargo tree -d`. Редактор и клиент используют одну версию рендерера. Сначала выполните проверки на зафиксированном наборе.

~~~sh
cargo fmt --check
cargo check --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked --release --workspace
target/release/asset-compiler --check
target/release/breakwater --range
~~~

Для отдельного сервера достаточно `cargo build --release --locked -p breakwater-server`. Список параметров выведет `breakwater-server --help`. Для прямого запуска из PowerShell используйте `.\target\release\breakwater.exe`. Путь к подготовленному набору данных задаёт переменная BREAKWATER_ASSETS. Следующий приоритет имеет папка assets рядом с исполняемым файлом. Последним проверяется рабочий каталог.

## Где менять код

| Задача | Каталоги | Граница ответственности |
| --- | --- | --- |
| Цикл симуляции, камера, задачи, данные | engine/core, ecs, scene | Часы с фиксированным шагом, пул Rayon, данные сцены и проверка маршрутов |
| Отрисовка | engine/renderer, shaders | wgpu, WGSL, тени, кадр HDR, освещение и видимость. Правил матча здесь нет |
| Контент | engine/assets, animation | Импорт glTF, вычисление поз, смешивание, скиннинг и двухзвенная IK |
| Мир | engine/physics, navigation | Запросы Rapier, кинематическое перемещение, построение навигации и поиск пути |
| Звук, ввод, эффекты и интерфейс | engine/audio, voice, input, particles, ui, profiler | CPAL, пространственный микшер, кодек и очереди отряда, события winit, частицы, egui и измерения |
| Состояние матча | game/shared, movement, weapons, game_modes, bots | Симуляция без окон, конфигурация оружия, попадания, экономика, цели и боты |
| Обмен данными | engine/networking, game/session, game/server | UDP, доставка, серверный тик, прогноз клиента, контроль входящих данных |
| Игра и инструменты | game/client, editor, tools | Главное меню, отображение матча, Tide Studio, конвертация и упаковка |

Новые правила реализуйте в общей симуляции и проверяйте без GPU. Клиент посылает намерения игрока. Сервер рассчитывает результаты. При изменении формата сообщений проверьте версию протокола, чтение повторов и совместимость пакетов. Игровой ID зависит от данных симуляции. При визуальной правке костюма оставьте карту и хитбоксы прежними, если правила не менялись.

## Blender и экспорт

Путь задаётся переменной BLENDER или через PATH. В Windows помощник также ищет исполняемый файл в Program Files/Blender Foundation. Проверенная команда в этой среде — `/usr/bin/blender --version`. Для прямого запуска отдельного этапа подходит `blender -b --factory-startup --python-exit-code 1 -P tools/blender/generate_assets.py -- operators`.

**Повторная генерация заменяет соответствующие исходные .blend и GLB.** Сохраните ручные изменения в системе контроля версий. Чтобы экспортировать вручную отредактированную сцену, откройте её в Blender и воспользуйтесь Tide Bridge. Установите файл tools/blender_addon/tide_bridge.py через Install from Disk. Укажите каталог assets для проекта или его отдельную копию. При разработке карты сохраняйте метки коллизий, поверхностей и игровых зон. В сценах Blender ось Z направлена вверх, север соответствует +Y. В glTF это +Y и −Z соответственно. Один метр равен одной игровой единице.

~~~sh
python tools/blender/run.py greybox map textures
python tools/blender/run.py weapons props operators effects library
python tools/blender/run.py map-preview rifle-preview operator-preview
target/release/map-compiler greybox
target/release/map-compiler caldera
target/release/asset-compiler
target/release/asset-compiler --check
blender -b --factory-startup --python-exit-code 1 -P tests/characters.py
blender -b --factory-startup --python-exit-code 1 -P tests/blender_bridge.py
~~~

Для мелких изменений передайте только нужную цель. Например, `python tools/blender/run.py rifle` обновит Rift. После изменения сцены заново соберите индекс, а при изменении коллизий и площадок также навигацию. Игровой клиент читает GLB из assets/models и assets/maps. Исходники в blender отделены от игровых файлов. Для клипов создаются кеши .motion с контрольной суммой исходного GLB. Компилятор проверяет геометрию, кости и позы и строит assets/catalog.json. Для навигации онлайновый и локальный матч используют одну карту.

Цель `viewmodels` пересобирает восемь моделей от первого лица без изменения мировых вариантов. Форму рук и манжет задают blender/scripts/sleeve.py и glove.py. В loading.py кисть следует за трансформацией магазина после захвата вплоть до установки. В модели дробовика она удерживает подвижное цевьё. Отдельная кость рукава вращается вокруг запястья, чтобы сохранять направление предплечья. После экспорта выполните `target/release/asset-compiler` и `cargo test --workspace baked_reloads`. Тест проверяет положение и ориентацию Grip.L относительно Socket.Load, стык в запястьях и направление костей обоих предплечий в двух видах перезарядки после импорта GLB.

Цель `map` создаёт две сцены. Архитектура, витражи, ящики, маркировка и коллизии находятся в blender/maps/caldera.blend. Подвижные элементы собраны в blender/props/caldera_drive.blend. Трансформации двенадцати роторов записаны относительно их осей. Для них экспортируется отдельный GLB с анимацией, который клиент проигрывает поверх неподвижных объектов карты. После обновления геометрии проверьте, сохранилось ли совпадение осей и опор. Для отдельной пересборки освещения и карты облаков выполните `python tools/blender/run.py lightmap sky`, затем `asset-compiler`. Просмотр окружения в Cycles доступен через цель `map-preview`. Изображения игры создаются самим рендерером командой `--capture`.

Клиент и редактор обычно используют встроенные шейдеры. При работе с WGSL задайте переменной TIDE_SHADER_DIR путь к локальной папке shaders перед запуском. Оба файла, forward.wgsl и resolve.wgsl, понадобятся уже при старте. После сохранения правки приложение проверит и заменит сразу весь набор конвейеров. Ошибка при повторной компиляции выводится в журнал. Пока вы её исправляете, приложение продолжит рисовать последней рабочей версией. Для обновления встроенных шейдеров пересоберите программы через Cargo.

Оба костюма имеют по 19 костей и два уровня детализации. Основной и дальний варианты должны разделять имена и длительность всех 15 клипов. Походка задаётся в blender/scripts/locomotion.py. При изменении длины шага согласуйте её с выбором клипа в game/client/src/content.rs. Отдельная проверка контролирует точки опоры стоп в исходных сценах. Тесты Rust проверяют их после импорта, положение рук, перезарядку при движении и контакт со ступенью.

## Проверка клиента и упаковки

~~~sh
target/release/breakwater --test-play --size 1024x576 --preset Low --frames 53 --capture smoke.png
target/release/tide-editor --nav --size 1224x690 --frames 5 --capture studio.png
python tests/reload.py
python tests/visibility.py
python benchmarks/udp.py
~~~

Для проверки интерфейса в отдельном сеансе X11 с xdotool и утилитой import из ImageMagick служат `python tests/window.py`, `python tests/editor_window.py` и `python tests/replay_window.py путь/к/файлу.replay`. Запускайте их по одному на свободном экране. Сценарии двигают мышь и перехватывают фокус.

Пример контрольной записи без людей и сетевых адресов в файле повтора

~~~sh
target/release/breakwater-server --bind 127.0.0.1:0 --wait 0 --ticks 1280 --buy 1.5 --record bots.replay
target/release/field-test replay=bots.replay
target/release/breakwater --replay bots.replay
~~~

Для локальной сборки Windows из PowerShell после `cargo build --release --workspace --locked`

~~~sh
python tools/package.py win64 --demo bots.replay
python tools/package.py win64 --server
python tests/distribution.py
python tools/package.py source
~~~

На Linux укажите linux вместо win64. Для кросс-сборки установите MinGW-w64, добавьте цель через `rustup target add x86_64-pc-windows-gnu` и задайте CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER. Соберите workspace с `--target x86_64-pc-windows-gnu`. Упаковщик на Linux выбирает эту папку при указании win64. Нативный field-test нужен для проверки демонстрационной записи. Сконфигурировав Wine, запустите `python tests/distribution.py --wine`. Проверка открывает распакованные файлы из временных каталогов и сверяет размеры кадров, счёт полигона и запись выделенного сервера. Проверка Wine не покрывает нативный DX12.

В dist создаются ZIP и суммы SHA-256. Опция --demo требует заранее проверенную запись. Без неё для проверки архивов передайте --no-demo. Для архива исходников упаковщик использует `git ls-files`. Добавьте новые файлы в индекс до упаковки. Методика измерений и оборудование описаны в [benchmarks](../benchmarks/README.md). Открытые задачи и ограничения собраны в [дорожной карте](../ROADMAP.md).

## Проверка голоса

- `cargo test -p field-test --test live_radio` подключает четыре экземпляра сетевой части клиента к серверу. Проверяет передачу, отключение звука, смену команды с зажатой клавишей и уничтожение сессии. Работает без аудиоустройств и графики.
- `python3 benchmarks/udp.py --radio` проверяет доставку при задержке и потере пакетов. Для проверки обеих платформ служит `python3 benchmarks/crossplay.py --radio`.
- `python3 tests/radio_window.py` запускает на отдельном дисплее X11 три release-клиента и сервер. Нужны xdotool, ImageMagick, pulseaudio, pulseaudio-utils и плагин PulseAudio для ALSA. Скрипт создаёт свой сервер PulseAudio без конфигурации пользователя, виртуальные выходы и генератор 500 Гц. Все входы CPAL привязаны к монитору генератора. Сценарий проверяет согласие, нажатие, отпускание и потерю фокуса. В .run/radio остаются измерения и снимки. Не совмещайте этот тест со сборкой на машине с малым числом ядер.
