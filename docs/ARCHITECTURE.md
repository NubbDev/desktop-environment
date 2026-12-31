# Architecture

## Process Boundary (Long-Term Target)

- **`de-shell` daemon (`iced_exwlshell`, `keep_compositor_alive = true`, `StartMode::Background`)**: Single process hosting lightweight desktop surfaces—bar, dock, transient popups, OSDs, notifications, and session lock.
- **Separate processes over IPC (future):** Heavy workloads (`de-wallpaper` live `wgpu` shader wallpaper, `de-audio` PipeWire/VST3+CLAP host, `de-settings`) run out-of-process so GPU/audio pipelines never stall shell input or animations.

## Crate Boundaries

| Crate | Kind | Responsibility | Strict Boundary |
| --- | --- | --- | --- |
| `crates/de-ui` | lib | Pure UI widgets (`Interactive`, `Reveal`, `Measure`, `FindBounds`), spring motion presets, surface interpolation, and `tokens` (`Palette`, `Spacing`, `Radii`, `Typography`). | **No** `iced_exwlshell`, Wayland, or IPC dependencies. All widgets are generic over `Renderer: iced_core::Renderer` for headless `UserInterface` testing. |
| `crates/de-core` | lib | Dynamic multi-window runtime (`ShellApp`, `ShellRunner`), type-erased window registry (`ErasedWindow`, `TypedWindow`, `WindowBuilder`), `SharedStore`, `ShellCtx`/`WindowCmd`, `LayerMeta`/`SizingMode`, `Monitors`/`MonitorFilter`, `ImageCache`, `SurfaceRegion`, explicit `RootMsg` (`WindowAction`, `MonitorAction`, `ImageAction`, `ShellAction`, `StoreChanged`), and Wayland layer-shell / `xdg_popup` orchestration (`iced_exwlshell` 0.21.4). | Free of `iced_widget` (uses an internal zero-sized `Empty` fallback widget). |
| `crates/de-ipc` | lib | Compositor-independent Unix-domain socket transport (`IpcServer`, `IpcConnection`, `IpcClient`) with 4-byte length-prefixed JSON framing and starter `ShellCommand`/`ShellReply` protocol enums. | Each daemon owns its own `$XDG_RUNTIME_DIR/de/<service>.sock` (no central broker). |
| `crates/playground` | bin | Fast live Wayland verification harness consuming `de-core` and `de-ui`. | No production shell features. |

## Two-Tier Animation Model & `iced_exwlshell` Dispatch

In `iced_exwlshell` 0.21.4 (`handle_normal_dispatch`):
- Whenever `self.messages` is **non-empty**, `iced_exwlshell` calls `UserInterfaces::extract_all()`, rebuilding (`view()` + `diff()` + `layout()`) **every** open window—even when `Daemon::redraw_scope` restricts repainting.
- When `self.messages` is **empty** and a widget calls `shell.request_redraw()`, only that single window refreshes.

Therefore:
1. **Tier 1 (60–144 Hz micro-interactions & springs):** Live inside `de-ui` custom widgets using private `Widget::Tree` state (`Animated<f32>`), `Event::Window(window::Event::RedrawRequested(now))`, and `shell.request_redraw()`. They emit **zero** messages per frame, stop requesting redraws as soon as springs settle (0% idle CPU), and never call `shell.invalidate_layout()` for paint-only properties.
2. **Tier 2 (Discrete state transitions & cross-window sync):** Routed through `RootMsg`:
   - `RootMsg::Window(WindowAction::Message(_, _))` & `RootMsg::StoreChanged` -> `Scope::All` *(because `iced_exwlshell` 0.21.4 calls `extract_all()` and rebuilds every open window whenever `messages` is non-empty, resetting `last_status: Option<Status>` to `None` on standard `iced_widget`s like `pick_list` and `button`; scoping to `Scope::Window(id)` leaves other windows with `last_status == None`, silently breaking their hover/open redraws until another message forces a redraw)*
   - `RootMsg::Shell(ShellAction::RedrawWindow { id })` -> `Scope::Window(id)`
   - `RootMsg::Window(WindowAction::Resized | Closed)` and other `RootMsg::Shell(_)` actions -> `Scope::None`

## Explicit Message Organization (No Proc-Macro Injection)

`RootMsg` intentionally avoids `#[to_exwlshell_message]` / `#[to_layer_message]` macro injection. Instead:
- Per-window runtime events live in `WindowAction` (`crates/de-core/src/message/window.rs`) under `RootMsg::Window(WindowAction)`.
- Wayland/`iced_exwlshell` actions live in `ShellAction` (`crates/de-core/src/message/shell.rs`) under `RootMsg::Shell(ShellAction)`, with explicit `TryInto<ExWlShellCustomActionWithId> for RootMsg`.
- Neither `ErasedMsg` nor `RootMsg` requires `Clone` (unless `iced_exwlshell`'s `debug` feature is enabled).

## Surface Sizing Modes (`SizingMode`)

- **`SizingMode::Fixed`**: Static layer size (bars, docks). No `Measure` wrapper.
- **`SizingMode::AutoResize { max_size }`**: `ShellApp::view` wraps the window's element in `de_ui::measure(...)` with optional `max_size` and `.on_resize(...)`. When `max_size` is `None`, `Measure` lays out with `Limits::NONE` so surfaces grow freely to their intrinsic content size; when `Some(max)`, `Measure` caps layout to `Limits::new(Size::ZERO, max)`. `LayerMeta::record_resize` deduplicates against `last_size` and converts via `Extent::try_px` before emitting `ShellAction::LayoutChange`.
- **`SizingMode::MaxBoundsInputRegion { max_size }`**: Allocates the Wayland surface at `max_size` up front so animated floating shells never spam `LayoutChange` at 60–144 Hz; pointer hit-testing is updated via `ShellAction::SetInputRegion` or `de_core::SurfaceRegion`.

## Wayland-First / Compositor-Independent Floating Pills
- Prefer **standard Wayland protocols** (`wlr-layer-shell`, `wl_region` input regions, `ext-background-effect-v1` blur regions) and **compositor-independent `wgpu` shadows** over WM-specific rules (e.g. Hyprland-only `layerrule`s).
- Bars and docks use a **single transparent layer surface** with extra transparent headroom for soft `wgpu` drop shadows (e.g. `LayerSize::fill_width(54)` with `exclusive_zone = 40`).
- Wrapping each pill in `de_core::pill_region(...)` (or `hit_region(...)`) automatically emits `InputRegionActions` (making gaps between pills click-through on every Wayland compositor) and `BlurRegions` (`ext-background-effect-v1` per-pill blur on supporting compositors) via `iced_exwlshell`'s `SurfaceRegionsCollector`.

## Multi-Monitor Lifecycle (`de_core::monitor`)
- `ShellRunner` wires `iced_exwlshell::shell::channel()` into `ExWlSettings::shell_broadcast` and `ShellApp::subscription()`, streaming `OutputAdded`, `OutputUpdated`, `OutputRemoved`, and `WindowOutputChanged` as `RootMsg::Monitor(MonitorAction)`.
- `Monitors` is seeded automatically in `SharedStore`, so any window can query connected monitors' names, logical `width`/`height`, physical pixel dimensions, scale factor, and position (`store.get::<Monitors>()`).
- **Duplicated surfaces (bars, docks):** Register via `ctx.open_on_all_monitors(factory)`. `ShellApp` instantiates one surface per connected monitor (automatically pinning `output_option` to that monitor), duplicates onto newly hot-plugged monitors, and closes them when a monitor disconnects.
- **Single-monitor surfaces (launchers, OSDs, popups):** Open via `ctx.open_layer(...)` (`OutputOption::LastOutput`) or pin to a specific monitor with `ctx.open_layer_on(&monitor, ...)`.

## Verified Crate Gotchas

- **`iced_anim` 0.3.2:** `Spring::tick` clamps frame delta to `MAX_DURATION = 33ms` and settles at `0.005`—headless tests must step in `<= 33ms` (e.g., 16 ms) increments. Springs can overshoot `0.0..=1.0`, so `de-ui::style` clamps `t` on color/border/radius interpolation. Avoid nesting `AnimationBuilder` and avoid `Animation` for micro-interactions.
- **`iced_exwlshell` 0.21.4:** `LayerShellSettings::default()` uses `StartMode::Active`; `ShellRunner` explicitly sets `StartMode::Background` and `keep_compositor_alive: true`. `SurfaceRegionsCollector` runs automatically in `handle_refresh_event`.
- **`iced_futures` 0.14:** `Subscription::map` enforces zero-sized closures (`check_zero_sized`)—window subscriptions erase via `.with(id).map(fn_item)` using non-capturing function items.
- **`iced_runtime` 0.14:** `UserInterface::update(&[], ...)` dispatches zero events and never invokes `Widget::update`; headless tests must pass at least one event.
