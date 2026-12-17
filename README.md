# Breakwater · Tide

Оригинальный тактический FPS на Rust. В составе проекта есть исходники Blender и готовые для игры ресурсы. Для запуска из корня проекта установите Rust stable (1.90+) и выполните

```sh
cargo run --release -p breakwater -- --range
```

Windows 10/11 x64 — основная цель. На Linux нужен X11, драйвер Vulkan и заголовки ALSA. В сборку сервера графика и Blender не входят.

Управление полигоном — WASD, мышь, ЛКМ, ПКМ, пробел, Shift, Ctrl, R для перезарядки и F для осмотра. Клавиши 1–4 меняют слоты, B открывает арсенал, F2 настройки, F3 профайлер.

```sh
cargo run --release -p breakwater -- --range --test-play --frames 49 --size 800x450 --preset Low --capture reload.png
python tools/blender/run.py greybox map textures weapons props
```

Задания на продолжение и статус см. [ROADMAP.md](ROADMAP.md).
