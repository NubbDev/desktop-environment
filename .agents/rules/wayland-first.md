---
trigger: always_on
description: Keep the desktop framework compositor-independent by preferring standard Wayland protocols and wgpu rendering over WM-specific hacks.
---

# Wayland-First / WM-Independence Rule

- Prefer **standard Wayland protocols** (`wlr-layer-shell`, `wl_region` input regions, `ext-background-effect-v1` blur regions, `xdg-popup`, `ext-session-lock`) and **compositor-independent `wgpu` rendering** (e.g. `iced` `Shadow`, `de-ui` `Interactive`/`Reveal`) over window-manager-specific features or rules (such as Hyprland-only `layerrule`s).
- Never couple `crates/de-ui` or `crates/de-core` to a specific compositor (`hyprland`, `niri`, `sway`); any compositor-specific IPC belongs in optional backend adapters later.
