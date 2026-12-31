# Framework API Reference

## `de-ui` (Pure UI, Motion & Measurement)

### Motion Presets (`de_ui`)
- `snappy() -> Mode` — 160 ms spring for hover highlights, toggles, and press feedback.
- `smooth() -> Mode` — 260 ms spring for panels, pills, and cards.
- `slow() -> Mode` — 420 ms spring for larger surface reveals.

### Styling & Interpolation (`de_ui`)
- `InteractionState` — `Idle | Hovered | Pressed`.
- `SurfaceStyle { background: Color, border: Border }`.
- `lerp`, `lerp_color`, `lerp_radius`, `lerp_border`, `lerp_surface_style` — all clamp `t` to `0.0..=1.0` (and border width `>= 0.0`) so spring overshoot never produces invalid RGBA channels or negative radii/widths.

### `Interactive` Widget (`de_ui::interactive`)
Wraps any element with `Widget::Tree`-isolated hover and press spring animations (`Animated<f32>`), forwarding `update`, `draw`, `operate`, `mouse_interaction`, and `overlay`.
```rust
de_ui::interactive(content)
    .width(Length::Shrink)
    .height(Length::Shrink)
    .padding(Padding::from([8, 14]))
    .hover_mode(de_ui::smooth())
    .press_mode(de_ui::snappy())
    .style(|theme, interaction| SurfaceStyle { /* ... */ })
    .on_press(MyMsg::Clicked) // or .on_press_with(|| ...)
    .interaction(mouse::Interaction::Pointer)
```

### Design Tokens (`de_ui::tokens`, re-exported at root)
- `Tokens::dark()` / `Tokens::default()` bundles `palette: Palette`, `spacing: Spacing`, `radii: Radii`, and `typography: Typography`.
- `Palette::interactive_surface(state, accent, radius) -> SurfaceStyle` styles `de_ui::interactive` controls consistently across `Idle`, `Hovered`, and `Pressed`.

### `Reveal` Widget (`de_ui::reveal`)
`Widget::Tree`-driven mount/exit transition wrapper for popups, OSDs, notifications, and drawers:
```rust
de_ui::reveal(state.open, content)
    .mode(de_ui::smooth())
    .slide(Vector::new(0.0, -14.0))
    .collapse(CollapseAxis::None) // or Vertical / Horizontal
    .animate_on_mount(false)
    .on_hidden(MyMsg::Closed)
```
- `CollapseAxis::None` is strictly paint-only (clips/slides via `start_layer` + `start_transformation`, never calls `shell.invalidate_layout()`).
- Blocks pointer input while hidden/exiting and fires `on_hidden` once after settling (cancels automatically if re-shown mid-exit).

### `Measure` Widget & `FindBounds` (`de_ui::measure`)
Wraps floating content to measure its natural bounds (`Limits::NONE` when `max_size` is `None`, or `Limits::new(Size::ZERO, max)` when `Some(max)`), with ceiling rounding, zero/NaN/infinity rejection, and deduplicated resize callbacks:
```rust
de_ui::measure(content)
    .id(widget::Id::new("panel"))
    .max_size(Size::new(360.0, 520.0))
    .on_resize(|size: Size<u32>| MyMsg::Resized(size))
```
- `FindBounds::new(id: widget::Id)` implements `Operation<Rectangle>` to query measured bounds headlessly or via tasks.

---

## `de-core` (Multi-Window Runtime & Wayland Layer-Shell)

### `SharedStore`
Type-indexed store (`HashMap<TypeId, Box<dyn Any>>`) shared across all windows:
- `SharedStore::new()`
- `insert<T: 'static>(&mut self, value: T) -> Option<T>`
- `get<T: 'static>(&self) -> Option<&T>`
- `get_mut<T: 'static>(&mut self) -> Option<&mut T>`
- `get_or_insert_with<T: 'static>(&mut self, f: impl FnOnce() -> T) -> &mut T`
- `get_or_default<T: Default + 'static>(&mut self) -> &mut T`
- `remove<T: 'static>(&mut self) -> Option<T>`
- `contains<T: 'static>(&self) -> bool`

### Messages (`RootMsg`, `WindowAction`, `MonitorAction`, `ShellAction`, `ErasedMsg`)
```rust
pub enum RootMsg {
    Window(WindowAction),
    Monitor(MonitorAction),
    StoreChanged,
    Shell(ShellAction),
}

pub enum WindowAction {
    Message(window::Id, ErasedMsg),
    Resized(window::Id, Size<u32>),
    Closed(window::Id),
}

pub enum MonitorAction {
    Added(MonitorInfo),
    Updated(MonitorInfo),
    Removed(u32),
    WindowOutputChanged { window: window::Id, output_id: Option<u32> },
}
```
- `RootMsg::window_event<M: Send + 'static>(id, msg)` constructs `RootMsg::Window(WindowAction::Message(id, ErasedMsg::new(msg)))`.
- `ShellAction` covers all `iced_exwlshell` 0.21.4 actions (`NewLayer`, `LayoutChange`, `MarginChange`, `LayerChange`, `ExclusiveZoneChange`, `KeyboardInteractivityChange`, `SetInputRegion`, `RemoveWindow`, `RedrawWindow`, popups, menus, blur, lock/unlock, etc.) and converts via `TryInto<ExWlShellCustomActionWithId> for RootMsg`.

### `WindowBuilder`, `build_window` & `ErasedWindow`
```rust
let window: Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> =
    de_core::build_window(MyState::default())
        .on_boot(|state, store, ctx| Task::none())
        .view(|state, store| /* Element<'_, MyMsg, Theme, iced::Renderer> */)
        .on_update(|state, msg, store, ctx| Task::none())
        .subscription(|state, store| Subscription::none())
        .title(|state, store| Some("Title".into()))
        .build();
```

### `ShellCtx` & `WindowCmd`
Passed into `boot` and `on_update` hooks to buffer runtime commands:
- `id()`, `open_layer(settings, sizing, window) -> WindowId`
- `open_layer_on(&monitor, settings, sizing, window) -> WindowId` — pins a single-monitor surface to one specific [`MonitorInfo`].
- `open_on_all_monitors(factory)` — duplicates a surface onto every connected and hot-plugged monitor, automatically cleaning up on disconnect.
- `open_on_monitors(filter, factory)` — duplicates onto monitors matching `MonitorFilter::only(["DP-1"])` (whitelist) or `MonitorFilter::except(["HDMI-A-1"])` (blacklist).
- `open_popup(settings, sizing, window) -> WindowId` — opens a Wayland `xdg_popup` using explicit `IcedNewPopupSettings` (supports `SizingMode::AutoResize` via `PopupReposition` and native click-outside dismissal).
- `open_popup_anchored(anchor_rect, size, sizing, window) -> WindowId` — anchors a popup directly to a widget's `Rectangle` (e.g. from `de_ui::FindBounds`) on the current surface.
- `reposition_popup(id, settings)` — repositions or resizes a mapped `xdg_popup`.
- `close_self()`, `close(id)`, `redraw_self()`, `redraw(id)`
- `set_layout(id, anchor, size)`, `set_margin(id, margin)`, `set_layer(id, layer)`
- `set_exclusive_zone(id, zone_size)`, `set_keyboard_interactivity(id, interactivity)`
- `set_input_region(id, callback)`
- `send_shell_action(action)`
- `fetch_image(url)` — deduplicated image fetch into `ImageCache` (RAM -> hashed disk cache -> HTTP(S), or local `file://` path).
- `prune_images()` — triggers immediate TTL + LRU eviction on `ImageCache`.
- `mark_store_changed()` — emits `RootMsg::StoreChanged` under `Scope::All`.

### Shared Image Cache (`ImageCache`, `ImageCacheConfig`, `ImageState`)
Seeded automatically in `SharedStore` (`store.get::<ImageCache>()`):
- `get(url) -> Option<Handle>` — returns cached `Handle` and atomically bumps `last_used` from `&self` (`view()`).
- `get_or_placeholder(url) -> Handle` — returns cached `Handle`, or a built-in 1×1 transparent placeholder (customizable via `set_placeholder(handle)`) when loading, missing, or offline/failed.
- `state(url) -> Option<&ImageState>` — inspect `Loading | Ready(Handle) | Failed(String)`.
- Defaults (`ImageCacheConfig::default()`): 30 min in-memory TTL, 128 entries / 64 MiB LRU cap, 7-day hashed on-disk cache (`$XDG_CACHE_HOME/de-shell/images/<fnv1a>.img`), 30 s failure cooldown, 5 min background prune sweep.

### Multi-Monitor Registry (`Monitors`, `MonitorInfo`)
Seeded automatically in `SharedStore` (`store.get::<Monitors>()`):
- `Monitors`: `all()`, `len()`, `is_empty()`, `get(id)`, `by_name("DP-1")`, `primary()`, `for_window(window_id)`.
- `MonitorInfo`: `id`, `name`, `size: Size<u32>` (`width()`, `height()`), `physical_size`, `position`, `scale_factor`, `output_option()`.

### `SurfaceRegion` (`de_core::region`)
Wraps a widget inside a transparent Wayland surface so `iced_exwlshell`'s `SurfaceRegionsCollector` automatically stages its `layout.bounds()` as a clickable `wl_region` (`InputRegionActions`) and/or `ext-background-effect-v1` blur rect (`BlurRegions`), leaving uncovered gaps click-through:
```rust
de_core::pill_region(my_pill)   // input = true, blur = true
de_core::hit_region(my_button)  // input = true, blur = false
de_core::surface_region(content).input(true).blur(false)
```

### `SizingMode` & `LayerMeta`
- `SizingMode::Fixed`
- `SizingMode::AutoResize { max_size: Option<Size> }`
- `SizingMode::MaxBoundsInputRegion { max_size: Size }`
- `LayerMeta::from_settings(&settings, sizing)`, `record_layout(anchor, size)`, `record_resize(size) -> Option<LayerSize>`.

### `ShellApp` & `ShellRunner`
- `ShellApp<Theme, Renderer>` is generic over `Renderer: iced_core::Renderer + 'static` and directly testable without Wayland (`boot`, `apply_cmds`, `update`, `view`, `subscription`, `title`, `redraw_scope`).
- `ShellRunner<Theme, Renderer>` launches the `iced_exwlshell::daemon` with `StartMode::Background`, `keep_compositor_alive = true`, and `redraw_scope(ShellApp::redraw_scope)`:
```rust
ShellRunner::<Theme, iced::Renderer>::new("my-shell", |store, ctx| {
    store.insert(MySharedState::default());
    ctx.open_layer(settings, SizingMode::AutoResize { max_size: None }, my_window);
})
.theme(|_, _| Some(Theme::Dark))
.style(|_, _| iced::theme::Style {
    background_color: Color::TRANSPARENT,
    text_color: Color::WHITE,
})
.antialiasing(true)
.run()
```
- `de_core::wayland` re-exports `Anchor`, `BlurOption`, `BlurRegion`, `BlurRegions`, `Error`, `ExWlShellCustomAction`, `ExWlShellCustomActionWithId`, `Extent`, `IcedNewPopupSettings`, `InputRegion`, `InputRegionActions`, `KeyboardInteractivity`, `Layer`, `LayerSize`, `Margin`, `NewLayerShellSettings`, `OutputOption`, `PixelSize`, `PopupAnchor`, `PopupConstraintAdjustment`, `PopupGravity`, `PopupPlacement`, `Position`, `RegionActionCB`, and `Scope`.

---

## `de-ipc` (Cross-Process Unix-Socket IPC)

Each daemon binds its own socket under `$XDG_RUNTIME_DIR/de/<service>.sock` (`shell.sock`, `audio.sock`, `wallpaper.sock`):
- `IpcServer::bind_service("shell")` / `IpcServer::bind(path)` — probes for a live listener before cleaning up a stale socket file, and removes the socket file on `Drop`.
- `IpcServer::accept() -> IpcConnection` — `recv::<T>()` (`Ok(None)` on clean EOF) and `send(&msg)`.
- `IpcClient::connect_service("shell")` / `IpcClient::connect(path)` — `send(&msg)`, `recv::<T>()`, and `request::<Req, Resp>(&req)`.
- Framing (`write_frame` / `read_frame`): 4-byte big-endian length prefix + JSON payload (`MAX_FRAME_BYTES = 4 MiB`).
- Starter protocol types: `ShellCommand` (`Ping`, `ToggleSurface`, `ShowOsd`, `SetPalette`) and `ShellReply` (`Ok`, `Pong`, `Error`).
