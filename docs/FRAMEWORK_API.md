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

### `Measure` Widget & `FindBounds` (`de_ui::measure`)
Wraps floating content to measure its natural bounds with finite limits, ceiling rounding, zero/NaN/infinity rejection, and deduplicated resize callbacks:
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

### Messages (`RootMsg`, `WindowAction`, `ShellAction`, `ErasedMsg`)
```rust
pub enum RootMsg {
    Window(WindowAction),
    StoreChanged,
    Shell(ShellAction),
}

pub enum WindowAction {
    Message(window::Id, ErasedMsg),
    Resized(window::Id, Size<u32>),
    Closed(window::Id),
}
```
- `RootMsg::window_event<M: Send + 'static>(id, msg)` constructs `RootMsg::Window(WindowAction::Message(id, ErasedMsg::new(msg)))`.
- `ShellAction` covers all `iced_exwlshell` 0.21.4 actions (`NewLayer`, `LayoutChange`, `MarginChange`, `LayerChange`, `ExclusiveZoneChange`, `KeyboardInteractivityChange`, `SetInputRegion`, `RemoveWindow`, `RedrawWindow`, popups, menus, blur, lock/unlock, etc.) and converts via `TryInto<ExWlShellCustomActionWithId> for RootMsg`.

### `WindowBuilder` & `ErasedWindow`
```rust
let window: Box<dyn de_core::ErasedWindow<Theme, iced::Renderer>> =
    WindowBuilder::<MyState, MyMsg, Theme, iced::Renderer>::new(MyState::default())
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
- `close_self()`, `close(id)`, `redraw_self()`, `redraw(id)`
- `set_layout(id, anchor, size)`, `set_margin(id, margin)`, `set_layer(id, layer)`
- `set_exclusive_zone(id, zone_size)`, `set_keyboard_interactivity(id, interactivity)`
- `set_input_region(id, callback)`
- `send_shell_action(action)`
- `mark_store_changed()` — emits `RootMsg::StoreChanged` under `Scope::All`.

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
- `de_core::wayland` re-exports `Anchor`, `BlurOption`, `Error`, `ExWlShellCustomAction`, `ExWlShellCustomActionWithId`, `Extent`, `InputRegion`, `KeyboardInteractivity`, `Layer`, `LayerSize`, `Margin`, `NewLayerShellSettings`, `OutputOption`, `RegionActionCB`, and `Scope`.
