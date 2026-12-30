# PPL Launcher (PepeLand 26.3 Fabric) — 100% Native Rust

Автономный **100% нативный Rust-лаунчер** для **PepeLand 26.3 (Fabric)** в одном `.exe` файле (`winit` + `wgpu` DX12/Vulkan/GL + `egui`) — работает на всех версиях **Windows 10 (1607–22H2)** и **Windows 11 (21H2–25H2)** (x64, **без .NET, без WebView2/Chromium и без сторонних DLL**).

![Главный экран PPL Launcher](docs/screenshots/01_play.png)

## Скачать

Скачайте последний готовый **`PPL-Launcher.exe`** со страницы [Releases](https://github.com/aleksandrilyin17-svg/PPL-Launcher/releases/latest).

- Файл **`PPL-Launcher.exe`** полностью автономный — его можно положить прямо на Рабочий стол без папок рядом.
- При первом запуске откроется мастер настройки: выберите папку для хранения настроек, скинов и файлов Minecraft (по умолчанию `%APPDATA%\PPL-Launcher`).

## Скриншоты

### Гардероб 3D-косметики (нативный GPU-рендер на `wgpu`)
![Гардероб PPL](docs/screenshots/02_wardrobe.png)

### Адвент-календарь PPL
![Адвент-календарь PPL](docs/screenshots/04_advent.png)

### Настройки и мастер первого запуска
![Настройки запуска](docs/screenshots/05_settings.png)
![Мастер первого запуска](docs/screenshots/06_setup.png)

### Схемы (в разработке)
![Схемы в разработке](docs/screenshots/03_schematics.png)

## Архитектура (100% Rust Cargo Workspace)

- **`crates/ppl_core_lib`** — единое Rust-ядро без FFI-прослоек внутри процесса лаунчера: Vulkan 1.2+ инспектор, SHA-1/SHA-256, воксельный 3D-мешер скинов, 19-пружинная физика, SoA-фейерверки, SLP-пингер, парсер `.bbmodel`, конфиги, косметика/адвент, `.mrpack`-инсталлятор, провижинер Java 25/MC 26.3/Fabric, запуск игры, Microsoft Device Code OAuth + Windows DPAPI (`crypt32.dll`), Discord IPC v1 (Named Pipes), автообновление, авто-оптимизатор ПК и 8 клиентских Horizon-ядер.
- **`crates/ppl_core_dll` -> `ppl_core.dll`** — тонкая pure-`std` C-ABI обёртка (0 внешних крейтов, 0 сторонних DLL), вшитая внутрь `PPL-Launcher.exe` исключительно для Java 25 Horizon FFM `-javaagent` (`assets/ppl_rust_agent.jar`).
- **`crates/ppl_launcher` -> `PPL-Launcher.exe`** — нативный GPU-интерфейс (`winit` + `wgpu` с автовыбором DX12/Vulkan/GL + `egui`), нативный 3D GPU-рендерер аватара и всех 20+ `.bbmodel` моделей косметики + чисто-Rust генератор Windows PE COFF `.rsrc` в `build.rs` (иконка, `PerMonitorV2`/`longPathAware` манифест, `VS_VERSIONINFO`, логотип, `ppl_core.dll`, `ppl_rust_agent.jar`, архив `assets/`+`models/` и сборка `PPL-26.3-fabric.mrpack`).

## Возможности

- **Полная автономность без ModrinthApp и ручной установки Java**: на чистом ПК лаунчер сам скачивает официальную **Java 25** (Adoptium Temurin / Azul Zulu), клиент **Minecraft 26.3**, **Fabric Loader**, библиотеки и игровые ассеты с проверкой SHA-1/SHA-256.
- **Vulkan по умолчанию, дисковый кэш шейдеров и многопоточность**: при запуске Minecraft 26.3 автоматически включается нативный бэкенд **Vulkan** (`preferredGraphicsBackend:"vulkan"` + CLI `--graphicsBackend VULKAN` при подтверждённом драйвере Vulkan 1.2+), настраивается постоянный дисковый кэш пайплайнов/шейдеров (`VK_PIPELINE_CACHE_DIR` / `__GL_SHADER_DISK_CACHE_PATH`), работают **Sodium 0.9.4 (VKIndirectDrawBatch)**, **Polydium (VulkanMod+) 1.5.3**, **Iris 1.12.3**, **ZakoOpt 2.1.12**, **Chunky 1.5.116** и пропатченный **Voxy 0.2.21-beta**.
- **Horizon-Bridge Java 25 FFM Agent (`assets/ppl_rust_agent.jar` + `ppl_core.dll v1.7`)**: внутри процесса Minecraft 26.3 работают 8 нативных Rust-ядер (Frustum AABB Culling, параллельный SoA-степпер частиц чанками по 1 000, упаковщик вершин чанков 20 B/вершину, батч-интерполяция 4×4 матриц сущностей, генератор индекс-буферов квадов, single-batch упаковщик HUD, smooth lighting + AO, 3D BFS окклюзия секций).
- **Нативный Discord Rich Presence на Rust** (`discord_ipc.rs`): Windows Named Pipes `\\.\pipe\discord-ipc-0..9`, 0 внешних крейтов и DLL, динамические статусы (RU + EN) и тумблер в Настройках.
- **Авто-настройка под твой ПК и пресеты производительности** (`Макс. FPS` / `Баланс` / `Ультра` + `Авто`): на базе нативных Rust-проб CPU/RAM/GPU/VRAM/Vulkan 1.2+ безопасно настраивает RAM, потоки, Vulkan/OpenGL (с подсказкой об обновлении драйвера), графические ключи `options.txt` (не трогая бинды, звук, язык и мышь) и конфиги Sodium / ImmediatelyFast / ZakoOpt / Voxy / Iris с откатом в 1 клик (`DataDir\backups\pre_optimize\`).
- **Модульная система автообновления (`UpdateProvider` / `UpdateManifest`)**: `GitHubReleasesUpdateProvider` (`ETag` 304) и готовый `CustomServerUpdateProvider` для переезда на собственные серверы PepeLand с заделом под «тонкие» патчи (~7–10 МБ + локальный SHA-256 кэш `.mrpack`), строгий HTTPS, проверка PE64 и SHA-256 в Rust и атомарное самообновление `.exe` с откатом `.bak`.
- **Мультиаккаунт Microsoft (Device Code OAuth)** с 1-клик переключением профилей, 2D мини-головами скинов, дедупликацией по UUID, полной обратной совместимостью со старым `auth.dat` (Windows DPAPI `CryptProtectData`/`CryptUnprotectData`) и локальным тестовым режимом.
- **3D-превью скина и косметики на `wgpu`** (воксельные оверлеи без дырок, 20+ `.bbmodel` моделей, 6-сегментный тканевый плащ + кастомный PNG, 19-пружинная физика, поворот на 180°, новогодний салют 2027), **Снимки экрана**, **Схемы** (в разработке), **Адвент-календарь PPL (41 день)**.

## Памятка

Внутриигровая песня **«ПОТОП»** (МайнШоу, L1ckra feat. PWGood) в ресурспаке сборки добавлена **неофициально**, исключительно для ознакомления. Все права принадлежат авторам.

## Сборка из исходников (Windows 10/11)

Положите `PPL-26.3-fabric.mrpack` в папку `pack\` (нужен только Rust toolchain `stable-x86_64-pc-windows-gnu`, внешние MinGW/MSVC/.NET не требуются) и выполните:

```powershell
.\build.ps1
```
