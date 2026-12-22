# Liquid Desktop in Rust

Widgets, the settings window and the Dynamic Island in one native program (`--island` starts the island).
Виджеты, окно настроек и динамический остров — одна программа (остров запускается с `--island`).

## Build / Сборка

Windows 10/11 and [Rust](https://rustup.rs) (MSVC). / Нужны Windows 10/11 и [Rust](https://rustup.rs) (MSVC).

- `cargo build --release` → `target/release/liquid-desktop.exe`; faster while developing / быстрее при разработке: `cargo build --profile fast`
- tests / тесты: `cargo test --profile fast`
- installer, zip and version.json / установщик, zip и version.json: `py -3.12 release/build.py` (needs / нужен [Inno Setup 6](https://jrsoftware.org/isinfo.php)) → `release/build`

Settings live in `desktop-widgets/config.json`, `dynamic-island/config.json` and `state.json` next to the exe.
Настройки лежат рядом с exe: `desktop-widgets/config.json`, `dynamic-island/config.json` и `state.json`.

## Code / Код

- `src/gpu.rs`, `src/glass.hlsl` — desktop capture, blur, glass shader / захват стола, размытие, шейдер стекла
- `src/paint.rs` — drawing and text / рисование и текст
- `src/app.rs`, `src/win.rs`, `src/main.rs` — main loop, windows, mouse / главный цикл, окна, мышь
- `src/widgets/` — widgets / виджеты
- `src/catalog.rs`, `src/page_*.rs`, `src/theme_editor.rs` — settings window / окно настроек
- `src/island/` — Dynamic Island / остров
- `assets/extra.json` — translations / переводы: `"key": [en, uk, es]`

## Checks without windows / Проверка без окон

`--shapes DIR`, `--panes DIR widgets settings themes weather island mods`, `--island-shot DIR`, `--bench SECONDS`
