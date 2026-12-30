# Design Tokens & Motion System

## Implemented (`crates/de-ui`)

### Motion Presets (`de_ui::motion`)
All presets use `iced_anim::animated::Mode::Spring` with `Motion::default()` tuned by duration:

| Preset | Duration | Intended Use |
| --- | --- | --- |
| `de_ui::snappy()` | `160 ms` | Hover highlights, toggles, press feedback |
| `de_ui::smooth()` | `260 ms` | Panels, pills, interactive cards |
| `de_ui::slow()` | `420 ms` | Larger surface reveals and layout transitions |

### Surface Interpolation Contract (`de_ui::style`)
- Every animated surface exposes a `SurfaceStyle { background: Color, border: Border }` per `InteractionState` (`Idle`, `Hovered`, `Pressed`).
- `lerp_color`, `lerp_radius`, `lerp_border`, and `lerp_surface_style` clamp `t` to `0.0..=1.0` and border widths to `>= 0.0` so spring overshoot never produces out-of-range RGBA channels or negative border widths/radii.
- Paint-only animations (`background`, `border`) must never call `shell.invalidate_layout()`.

---

## Planned (`de-ui::tokens` — Deferred)

The following token modules are planned for a future `crates/de-ui/src/tokens.rs` once the visual theme palette is finalized:
- **Color Palette:** Semantic surface layers (`surface_base`, `surface_elevated`, `surface_overlay`), foreground hierarchy (`text_primary`, `text_secondary`, `text_muted`), accent/state colors (`accent`, `success`, `warning`, `danger`), and translucent border strokes.
- **Spacing Scale:** Consistent `4 px` base grid (`XS = 4`, `SM = 8`, `MD = 12`, `LG = 16`, `XL = 24`).
- **Corner Radii:** Pill (`999.0`), control (`10.0`), card/popup (`14.0`), and bar/dock container radii.
- **Typography:** Default UI font family, monospace metrics font, and size ramp (`caption = 11`, `body = 13`, `subtitle = 14`, `title = 16`).
- **Optional `Measure::settle_delay` & `Reveal` widget:** Mount/unmount opacity/transform transitions and debounced auto-resize for animated floating shells.
