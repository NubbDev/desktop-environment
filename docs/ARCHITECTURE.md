# Architecture

## Process Boundary (Long-Term Target)

- **`de-shell` daemon (`iced_exwlshell`, `keep_compositor_alive = true`, `StartMode::Background`)**: Single process hosting lightweight desktop surfaces—bar, dock, transient popups, OSDs, notifications, and session lock.
- **Separate processes over IPC (future):** Heavy workloads (`de-wallpaper` live `wgpu` shader wallpaper, `de-audio` PipeWire/VST3+CLAP host, `de-settings`) run out-of-process so GPU/audio pipelines never stall shell input or animations.

## Crate Boundaries

| Crate | Kind | Responsibility | Strict Boundary |
| --- | --- | --- | --- |
| `crates/de-ui` | lib | Pure UI widgets, spring motion presets, surface interpolation, Wayland-free content measurement (`Measure`, `FindBounds`). | **No** `iced_exwlshell`, Wayland, or IPC dependencies. All widgets are generic over `Renderer: iced_core::Renderer` for headless `UserInterface` testing. |
| `crates/de-core` | lib | Dynamic multi-window runtime (`ShellApp`, `ShellRunner`), type-erased window registry (`ErasedWindow`, `TypedWindow`, `WindowBuilder`), `SharedStore`, `ShellCtx`/`WindowCmd`, `LayerMeta`/`SizingMode`, explicit `RootMsg` (`WindowAction`, `ShellAction`, `StoreChanged`), and Wayland layer-shell orchestration (`iced_exwlshell` 0.21.4). | Free of `iced_widget` (uses an internal zero-sized `Empty` fallback widget). |
| `crates/playground` | bin | Fast live Wayland verification harness consuming `de-core` and `de-ui`. | No production shell features. |

## Two-Tier Animation Model & `iced_exwlshell` Dispatch

In `iced_exwlshell` 0.21.4 (`handle_normal_dispatch`):
- Whenever `self.messages` is **non-empty**, `iced_exwlshell` calls `UserInterfaces::extract_all()`, rebuilding (`view()` + `diff()` + `layout()`) **every** open window—even when `Daemon::redraw_scope` restricts repainting.
- When `self.messages` is **empty** and a widget calls `shell.request_redraw()`, only that single window refreshes.

Therefore:
1. **Tier 1 (60–144 Hz micro-interactions & springs):** Live inside `de-ui` custom widgets using private `Widget::Tree` state (`Animated<f32>`), `Event::Window(window::Event::RedrawRequested(now))`, and `shell.request_redraw()`. They emit **zero** messages per frame, stop requesting redraws as soon as springs settle (0% idle CPU), and never call `shell.invalidate_layout()` for paint-only properties.
2. **Tier 2 (Discrete state transitions & cross-window sync):** Routed through `RootMsg`:
   - `RootMsg::Window(WindowAction::Message(id, erased))` -> `Scope::Window(id)`
   - `RootMsg::StoreChanged` -> `Scope::All`
   - `RootMsg::Shell(ShellAction::RedrawWindow { id })` -> `Scope::Window(id)`
   - `RootMsg::Window(WindowAction::Resized | Closed)` and other `RootMsg::Shell(_)` actions -> `Scope::None`

## Explicit Message Organization (No Proc-Macro Injection)

`RootMsg` intentionally avoids `#[to_exwlshell_message]` / `#[to_layer_message]` macro injection. Instead:
- Per-window runtime events live in `WindowAction` (`crates/de-core/src/message/window.rs`) under `RootMsg::Window(WindowAction)`.
- Wayland/`iced_exwlshell` actions live in `ShellAction` (`crates/de-core/src/message/shell.rs`) under `RootMsg::Shell(ShellAction)`, with explicit `TryInto<ExWlShellCustomActionWithId> for RootMsg`.
- Neither `ErasedMsg` nor `RootMsg` requires `Clone` (unless `iced_exwlshell`'s `debug` feature is enabled).

## Surface Sizing Modes (`SizingMode`)

- **`SizingMode::Fixed`**: Static layer size (bars, docks). No `Measure` wrapper.
- **`SizingMode::AutoResize { max_size }`**: `ShellApp::view` wraps the window's element in `de_ui::measure(...)` with optional `max_size` and `.on_resize(...)`. `LayerMeta::record_resize` deduplicates against `last_size` and converts via `Extent::try_px` before emitting `ShellAction::LayoutChange`.
- **`SizingMode::MaxBoundsInputRegion { max_size }`**: Allocates the Wayland surface at `max_size` up front so animated floating shells never spam `LayoutChange` at 60–144 Hz; pointer hit-testing is updated via `ShellAction::SetInputRegion` (or `iced_exwlshell::InputRegionActions`).

## Verified Crate Gotchas

- **`iced_anim` 0.3.2:** `Spring::tick` clamps frame delta to `MAX_DURATION = 33ms` and settles at `0.005`—headless tests must step in `<= 33ms` (e.g., 16 ms) increments. Springs can overshoot `0.0..=1.0`, so `de-ui::style` clamps `t` on color/border/radius interpolation. Avoid nesting `AnimationBuilder` and avoid `Animation` for micro-interactions.
- **`iced_exwlshell` 0.21.4:** `LayerShellSettings::default()` uses `StartMode::Active`; `ShellRunner` explicitly sets `StartMode::Background` and `keep_compositor_alive: true`. `SurfaceRegionsCollector` runs automatically in `handle_refresh_event`.
- **`iced_futures` 0.14:** `Subscription::map` enforces zero-sized closures (`check_zero_sized`)—window subscriptions erase via `.with(id).map(fn_item)` using non-capturing function items.
- **`iced_runtime` 0.14:** `UserInterface::update(&[], ...)` dispatches zero events and never invokes `Widget::update`; headless tests must pass at least one event.
