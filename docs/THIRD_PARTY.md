# Источники и лицензии

Игровая карта Caldera, модели и скелеты отрядов, оружие, движения, игровые объекты и поверхности создаются инструментами в `blender/scripts` через Python API Blender. Звуки синтезируются скриптом `tools/sound/synth.py`. Проект не включает игровые модели, карты, записи выстрелов, логотипы и интерфейсы Valve.

## Пространственный звук

В `assets/sounds/kemar.bin` входят укороченные импульсные отклики из MIT KEMAR normal pinna. Исходные измерения выполнили Bill Gardner и Keith Martin, MIT Media Lab Machine Listening Group, 1994. См. B. Gardner, K. Martin, *HRTF Measurements of a KEMAR Dummy-Head Microphone*, MIT Media Lab Perceptual Computing Technical Report 280, 1994. Условия использования и атрибуция находятся в `assets/sounds/KEMAR.txt`. Вспомогательный скрипт `tools/sound/kemar.py` использует libmysofa только для подготовки банка.

## Шрифты

- Barlow Condensed Bold распространяется с SIL Open Font License 1.1. Текст находится в `assets/fonts/Barlow-OFL.txt`.
- Open Sans Semibold поставляется с Apache License 2.0 и уведомлением в `assets/fonts/OpenSans-Apache-2.0.txt` и `assets/fonts/OpenSans-Notice.txt`.
- Уведомления о встроенных шрифтах egui включены вместе с лицензиями зависимостей Rust.

## Программные компоненты

Список версий находится в Cargo.lock. Для бинарных комплектов скрипт `tools/notices.py` читает граф зависимостей выбранных программ для платформы и собирает файл `docs/CRATE-NOTICES.txt`. В нём перечислены пакеты, их версии, идентификаторы лицензий, ссылки на crates.io и предоставленные авторами тексты уведомлений. Серверный комплект не требует шрифтов, звуков и моделей клиента. Blender устанавливается отдельно.
