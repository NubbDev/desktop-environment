# Design Tokens & Motion System

## Implemented (`crates/de-ui`)

### Token Bundle (`de_ui::tokens::Tokens`)
Build a token bundle with `Tokens::dark()`, `Tokens::one_dark_pro()`, or `Tokens::with_palette(Palette::...)`:

- **Built-in Palettes (`de_ui::Palette`):**
  - `Palette::dark()` — neutral dark-glass default
  - `Palette::one_dark_pro()` — One Dark Pro (`#282c34` base, `#393e48` elevated, `#abb2bf`/`#979eab` text, `#61afef` accent)
  - `Palette::catppuccin_mocha()` — Catppuccin Mocha
  - `Palette::tokyo_night()` — Tokyo Night
  - `Palette::gruvbox_dark()` — Gruvbox Dark
  - `Palette::nord()` — Nord
  - `Palette::dracula()` — Dracula
  - `Palette::rose_pine()` — Rosé Pine
- **Palette Roles:**
  - Surfaces: `surface_base`, `surface_elevated`, `surface_overlay`, `surface_interactive`
  - Borders: `border_subtle`, `border_strong`
  - Text: `text_primary`, `text_secondary`, `text_muted`
  - Accents / Status: `accent`, `success`, `warning`, `danger`
  - Helpers: `Palette::with_alpha(color, alpha)` and `palette.interactive_surface(state, accent, radius) -> SurfaceStyle`
- **Spacing (`de_ui::Spacing`, 4 px grid):** `xs = 4`, `sm = 8`, `md = 12`, `lg = 16`, `xl = 24`.
- **Radii (`de_ui::Radii`):** `sm = 6`, `control = 10`, `card = 14`, `pill = 999`.
- **Typography (`de_ui::Typography`):** `caption = 11`, `body = 13`, `subtitle = 14`, `title = 16`.

### Motion Presets (`de_ui::motion`)
All presets use `iced_anim::animated::Mode::Spring` with `Motion::default()` tuned by duration:

| Preset | Duration | Intended Use |
| --- | --- | --- |
| `de_ui::snappy()` | `160 ms` | Hover highlights, toggles, press feedback |
| `de_ui::smooth()` | `260 ms` | Panels, pills, interactive cards, drawers |
| `de_ui::slow()` | `420 ms` | Larger surface reveals and layout transitions |

### Surface Interpolation Contract (`de_ui::style`)
- Every animated surface exposes a `SurfaceStyle { background: Color, border: Border }` per `InteractionState` (`Idle`, `Hovered`, `Pressed`).
- `lerp_color`, `lerp_radius`, `lerp_border`, and `lerp_surface_style` clamp `t` to `0.0..=1.0` and border widths to `>= 0.0` so spring overshoot never produces out-of-range RGBA channels or negative border widths/radii.
- Paint-only animations (`Interactive` hover/press, `Reveal` with `CollapseAxis::None`) never call `shell.invalidate_layout()`.

---

## Deferred / Future
- Runtime theme switching (e.g. light palette / user-configured accent overrides stored in `SharedStore`).
- Optional `Measure::settle_delay` for debounced auto-resizing if needed by future shell panels.
