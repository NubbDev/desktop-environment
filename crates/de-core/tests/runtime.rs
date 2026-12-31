use std::any::TypeId;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use de_core::wayland::{
    Anchor, ExWlShellCustomAction, ExWlShellCustomActionWithId, Extent, LayerSize, Margin,
    NewLayerShellSettings, RegionActionCB, Scope,
};
use de_core::{
    ErasedMsg, LayerMeta, RootMsg, SharedStore, ShellAction, ShellApp, ShellCtx, SizingMode,
    WindowAction, WindowBuilder,
};
use iced_core::layout::{self, Layout};
use iced_core::mouse;
use iced_core::renderer;
use iced_core::widget::{Tree, Widget};
use iced_core::{Element, Length, Rectangle, Size, Transformation, window};
use iced_runtime::Task;

#[derive(Default)]
struct DummyRenderer;

impl iced_core::Renderer for DummyRenderer {
    fn start_layer(&mut self, _bounds: Rectangle) {}
    fn end_layer(&mut self) {}
    fn start_transformation(&mut self, _transformation: Transformation) {}
    fn end_transformation(&mut self) {}
    fn fill_quad(&mut self, _quad: renderer::Quad, _background: impl Into<iced_core::Background>) {}
    fn reset(&mut self, _new_bounds: Rectangle) {}
    fn allocate_image(
        &mut self,
        _handle: &iced_core::image::Handle,
        _callback: impl FnOnce(Result<iced_core::image::Allocation, iced_core::image::Error>)
        + Send
        + 'static,
    ) {
    }
}

struct DummyWidget;

impl<Message, Theme> Widget<Message, Theme, DummyRenderer> for DummyWidget {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(10.0), Length::Fixed(10.0))
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &DummyRenderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(Size::new(10.0, 10.0))
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut DummyRenderer,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

fn dummy_element<'a, M: 'a>() -> Element<'a, M, (), DummyRenderer> {
    Element::new(DummyWidget)
}

fn layer_settings(anchor: Anchor, size: LayerSize) -> NewLayerShellSettings {
    NewLayerShellSettings {
        size,
        anchor,
        ..Default::default()
    }
}

#[test]
fn shared_store_crud_and_type_isolation() {
    #[derive(Debug, PartialEq)]
    struct Counter(u32);
    #[derive(Debug, Default, PartialEq)]
    struct Label(String);

    let mut store = SharedStore::new();
    assert!(!store.contains::<Counter>());
    assert_eq!(store.get::<Counter>(), None);

    assert_eq!(store.insert(Counter(1)), None);
    assert!(store.contains::<Counter>());
    assert_eq!(store.get::<Counter>(), Some(&Counter(1)));

    store.get_mut::<Counter>().unwrap().0 += 4;
    assert_eq!(store.get::<Counter>(), Some(&Counter(5)));

    assert_eq!(store.insert(Counter(10)), Some(Counter(5)));
    assert_eq!(store.get_or_default::<Label>(), &Label(String::new()));
    store.get_mut::<Label>().unwrap().0 = "ready".into();

    assert_eq!(store.get::<Counter>(), Some(&Counter(10)));
    assert_eq!(store.remove::<Counter>(), Some(Counter(10)));
    assert!(!store.contains::<Counter>());
    assert_eq!(store.get::<Label>(), Some(&Label("ready".into())));
}

#[test]
fn erased_msg_roundtrip_and_mismatch_preserves_type_id() {
    #[derive(Debug, PartialEq)]
    struct MsgA(u32);
    #[derive(Debug, PartialEq)]
    struct MsgB(&'static str);

    let msg = ErasedMsg::new(MsgA(42));
    assert_eq!(msg.type_id(), TypeId::of::<MsgA>());
    assert_eq!(msg.downcast::<MsgA>().unwrap(), MsgA(42));

    let msg = ErasedMsg::new(MsgA(7));
    let err = msg.downcast::<MsgB>().unwrap_err();
    assert_eq!(err.type_id(), TypeId::of::<MsgA>());
    assert_eq!(err.downcast::<MsgA>().unwrap(), MsgA(7));
}

#[test]
fn layer_meta_deduplicates_resizes_and_rejects_zero() {
    let settings = layer_settings(Anchor::Top | Anchor::Right, LayerSize::px(120, 40));
    let mut meta = LayerMeta::from_settings(&settings, SizingMode::AutoResize { max_size: None });

    assert_eq!(meta.last_size, Some(Size::new(120, 40)));
    assert_eq!(meta.record_resize(Size::new(120, 40)), None);
    assert_eq!(meta.record_resize(Size::new(0, 40)), None);
    assert_eq!(meta.record_resize(Size::new(120, 0)), None);

    assert_eq!(
        meta.record_resize(Size::new(200, 60)),
        Some(LayerSize {
            width: Extent::px(200),
            height: Extent::px(60),
        })
    );
    assert_eq!(meta.record_resize(Size::new(200, 60)), None);

    meta.record_layout(Anchor::Bottom, LayerSize::px(300, 80));
    assert_eq!(meta.anchor, Anchor::Bottom);
    assert_eq!(meta.last_size, Some(Size::new(300, 80)));
}

#[test]
fn shell_app_isolates_window_state_handles_mismatched_msgs_and_nested_boot() {
    #[derive(Debug)]
    struct SharedCount(u32);
    #[derive(Debug)]
    struct MsgA(u32);
    #[derive(Debug)]
    struct MsgB(u32);

    let a_count = Arc::new(AtomicUsize::new(0));
    let b_count = Arc::new(AtomicUsize::new(0));
    let child_booted = Arc::new(AtomicUsize::new(0));

    let mut id_a = None;
    let mut id_b = None;
    let child_id_slot = Arc::new(std::sync::Mutex::new(None));

    let a_count_cb = Arc::clone(&a_count);
    let b_count_cb = Arc::clone(&b_count);
    let child_booted_cb = Arc::clone(&child_booted);
    let child_id_cb = Arc::clone(&child_id_slot);

    let (mut app, _boot_task) = ShellApp::<(), DummyRenderer>::boot(|store, ctx| {
        store.insert(SharedCount(0));

        let a = ctx.open_layer(
            layer_settings(Anchor::Top | Anchor::Right, LayerSize::px(100, 50)),
            SizingMode::AutoResize { max_size: None },
            WindowBuilder::<usize, MsgA, (), DummyRenderer>::new(0)
                .on_boot(move |_state, _store, child_ctx| {
                    let spawned = child_ctx.open_layer(
                        layer_settings(Anchor::Bottom, LayerSize::px(80, 30)),
                        SizingMode::Fixed,
                        WindowBuilder::<(), (), (), DummyRenderer>::new(())
                            .on_boot(move |_, _, _| {
                                child_booted_cb.fetch_add(1, Ordering::SeqCst);
                                Task::none()
                            })
                            .view(|_, _| dummy_element())
                            .build(),
                    );
                    *child_id_cb.lock().unwrap() = Some(spawned);
                    Task::none()
                })
                .view(|_, _| dummy_element())
                .on_update(move |state, MsgA(delta), store, ctx| {
                    *state += delta as usize;
                    a_count_cb.store(*state, Ordering::SeqCst);
                    store.get_mut::<SharedCount>().unwrap().0 += delta;
                    ctx.mark_store_changed();
                    Task::none()
                })
                .build(),
        );

        let b = ctx.open_layer(
            layer_settings(Anchor::Top | Anchor::Left, LayerSize::px(100, 50)),
            SizingMode::Fixed,
            WindowBuilder::<usize, MsgB, (), DummyRenderer>::new(10)
                .view(|_, _| dummy_element())
                .on_update(move |state, MsgB(delta), _store, _ctx| {
                    *state += delta as usize;
                    b_count_cb.store(*state, Ordering::SeqCst);
                    Task::none()
                })
                .build(),
        );

        id_a = Some(a);
        id_b = Some(b);
    });

    let id_a = id_a.unwrap();
    let id_b = id_b.unwrap();
    let child_id = child_id_slot.lock().unwrap().unwrap();

    // All three windows exist (including the nested one spawned in A's boot hook).
    assert_eq!(app.window_count(), 3);
    assert_eq!(child_booted.load(Ordering::SeqCst), 1);

    // Mismatched message type to Window A is safely dropped without panicking.
    let _ = app.update(RootMsg::window_event(id_a, MsgB(99)));
    assert_eq!(a_count.load(Ordering::SeqCst), 0);
    assert_eq!(app.store().get::<SharedCount>().unwrap().0, 0);

    // Valid message to Window A mutates A + SharedStore, leaves B untouched.
    let _ = app.update(RootMsg::window_event(id_a, MsgA(3)));
    assert_eq!(a_count.load(Ordering::SeqCst), 3);
    assert_eq!(b_count.load(Ordering::SeqCst), 0);
    assert_eq!(app.store().get::<SharedCount>().unwrap().0, 3);

    // Valid message to Window B mutates only B.
    let _ = app.update(RootMsg::window_event(id_b, MsgB(5)));
    assert_eq!(b_count.load(Ordering::SeqCst), 15);

    // WindowAction::Resized updates LayerMeta::last_size on Window A.
    let _ = app.update(
        WindowAction::Resized {
            window_id: id_a,
            size: Size::new(240, 90),
        }
        .into(),
    );
    assert_eq!(
        app.layer_meta(id_a).unwrap().last_size,
        Some(Size::new(240, 90))
    );

    // WindowAction::Closed removes the window from the registry.
    let _ = app.update(
        WindowAction::Closed {
            window_id: child_id,
        }
        .into(),
    );
    assert!(!app.contains_window(child_id));
    assert_eq!(app.window_count(), 2);

    // Close command via ShellCtx removes the window as well.
    let mut ctx = ShellCtx::<(), DummyRenderer>::new(id_b);
    ctx.close_self();
    let _ = app.apply_cmds(ctx.take_cmds());
    assert!(!app.contains_window(id_b));
    assert_eq!(app.window_count(), 1);
}

#[test]
fn redraw_scope_maps_all_root_msg_categories() {
    let id = window::Id::unique();

    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&RootMsg::window_event(id, 1u32)),
        Scope::All
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(
            &WindowAction::Resized {
                window_id: id,
                size: Size::new(10, 10),
            }
            .into()
        ),
        Scope::All
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&WindowAction::Closed { window_id: id }.into()),
        Scope::All
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&RootMsg::StoreChanged),
        Scope::All
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&ShellAction::RedrawWindow { id }.into()),
        Scope::Window(id)
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&ShellAction::RemoveWindow { id }.into()),
        Scope::None
    );
}

#[test]
fn root_msg_try_into_exwlshell_action() {
    let id = window::Id::unique();

    // Non-shell variants return Err(self).
    assert!(TryInto::<ExWlShellCustomActionWithId>::try_into(RootMsg::StoreChanged).is_err());
    assert!(
        TryInto::<ExWlShellCustomActionWithId>::try_into(RootMsg::window_event(id, 123u32))
            .is_err()
    );
    assert!(
        TryInto::<ExWlShellCustomActionWithId>::try_into(RootMsg::from(WindowAction::Resized {
            window_id: id,
            size: Size::new(10, 10),
        }))
        .is_err()
    );
    assert!(
        TryInto::<ExWlShellCustomActionWithId>::try_into(RootMsg::from(WindowAction::Closed {
            window_id: id,
        }))
        .is_err()
    );

    // ShellAction variants convert cleanly into ExWlShellCustomActionWithId.
    let converted: ExWlShellCustomActionWithId = ShellAction::LayoutChange {
        id,
        anchor: Anchor::Top | Anchor::Right,
        size: LayerSize::px(300, 120),
    }
    .pipe_into_root()
    .try_into()
    .unwrap();
    assert_eq!(converted.0, Some(id));
    assert!(matches!(
        converted.1,
        ExWlShellCustomAction::LayoutChange { .. }
    ));

    let converted: ExWlShellCustomActionWithId = ShellAction::NewLayer {
        id,
        settings: layer_settings(Anchor::Top, LayerSize::px(100, 32)),
    }
    .pipe_into_root()
    .try_into()
    .unwrap();
    assert_eq!(converted.0, None);
    assert!(matches!(
        converted.1,
        ExWlShellCustomAction::NewLayerShell { id: target, .. } if target == id
    ));

    let converted: ExWlShellCustomActionWithId = ShellAction::MarginChange {
        id,
        margin: Margin {
            top: 8,
            right: 8,
            bottom: 0,
            left: 0,
        },
    }
    .pipe_into_root()
    .try_into()
    .unwrap();
    assert_eq!(converted.0, Some(id));
    assert!(matches!(
        converted.1,
        ExWlShellCustomAction::MarginChange(_)
    ));

    let converted: ExWlShellCustomActionWithId = ShellAction::SetInputRegion {
        id,
        callback: RegionActionCB::new(|_region| {}),
    }
    .pipe_into_root()
    .try_into()
    .unwrap();
    assert_eq!(converted.0, Some(id));
    assert!(matches!(
        converted.1,
        ExWlShellCustomAction::SetInputRegion(_)
    ));

    let converted: ExWlShellCustomActionWithId = ShellAction::RemoveWindow { id }
        .pipe_into_root()
        .try_into()
        .unwrap();
    assert_eq!(converted.0, Some(id));
    assert!(matches!(converted.1, ExWlShellCustomAction::RemoveWindow));
}

trait PipeIntoRoot: Sized {
    fn pipe_into_root(self) -> RootMsg;
}

impl PipeIntoRoot for ShellAction {
    fn pipe_into_root(self) -> RootMsg {
        self.into()
    }
}

#[test]
fn surface_region_emits_input_and_blur_regions() {
    use de_core::wayland::{BlurRegion, BlurRegions, InputRegionActions};
    use iced_core::Point;
    use iced_core::widget::Operation;
    use iced_core::widget::tree::Tree;

    #[derive(Default)]
    struct Collector {
        input_count: usize,
        blur_regions: Vec<BlurRegion>,
    }

    impl Operation for Collector {
        fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
            operate(self);
        }

        fn custom(
            &mut self,
            _id: Option<&iced_core::widget::Id>,
            _bounds: Rectangle,
            state: &mut dyn std::any::Any,
        ) {
            if let Some(InputRegionActions(actions)) = state.downcast_ref::<InputRegionActions>() {
                self.input_count += actions.len();
            }
            if let Some(BlurRegions(regions)) = state.downcast_ref::<BlurRegions>() {
                self.blur_regions.extend_from_slice(regions);
            }
        }
    }

    let mut widget = de_core::pill_region(dummy_element::<()>());
    let mut tree = Tree::new(&widget as &dyn Widget<(), (), DummyRenderer>);
    let renderer = DummyRenderer;
    let node = widget
        .layout(&mut tree, &renderer, &layout::Limits::NONE)
        .move_to(Point::new(12.0, 6.0));
    let mut collector = Collector::default();
    widget.operate(&mut tree, Layout::new(&node), &renderer, &mut collector);

    assert_eq!(collector.input_count, 1);
    assert_eq!(
        collector.blur_regions,
        vec![BlurRegion {
            x: 12,
            y: 6,
            width: 10,
            height: 10,
        }]
    );

    // Rounded blur_radius emits inset scanline strips narrower at top/bottom than full width.
    let mut rounded = de_core::pill_region(dummy_element::<()>()).blur_radius(999.0);
    let mut tree = Tree::new(&rounded as &dyn Widget<(), (), DummyRenderer>);
    let node = layout::Node::new(Size::new(100.0, 20.0)).move_to(Point::new(0.0, 0.0));
    let mut rounded_collector = Collector::default();
    rounded.operate(
        &mut tree,
        Layout::new(&node),
        &renderer,
        &mut rounded_collector,
    );

    assert!(rounded_collector.blur_regions.len() > 1);
    let first = rounded_collector.blur_regions.first().unwrap();
    let last = rounded_collector.blur_regions.last().unwrap();
    assert!(first.width < 100 && first.x > 0);
    assert!(last.width < 100 && last.x > 0);
    assert_eq!(first.width, last.width);
}

#[test]
fn multi_monitor_registry_hotplug_duplication_and_unplug_cleanup() {
    use de_core::{MonitorAction, MonitorInfo, Monitors};

    let spawned_names = Arc::new(std::sync::Mutex::new(Vec::<(String, u32, u32)>::new()));
    let spawned_cb = Arc::clone(&spawned_names);

    let (mut app, _) = ShellApp::<(), DummyRenderer>::boot(move |_store, ctx| {
        ctx.open_on_all_monitors(move |monitor, _store| {
            spawned_cb.lock().unwrap().push((
                monitor.name.clone(),
                monitor.width(),
                monitor.height(),
            ));
            (
                layer_settings(
                    Anchor::Top | Anchor::Left | Anchor::Right,
                    LayerSize::fill_width(40),
                ),
                SizingMode::Fixed,
                WindowBuilder::<(), (), (), DummyRenderer>::new(())
                    .view(|_, _| dummy_element())
                    .build(),
            )
        });
    });

    assert_eq!(app.window_count(), 0);
    assert!(app.monitors().is_empty());

    // Monitor 1 connects -> duplicated bar spawns on DP-1.
    let mon1 = MonitorInfo::new_headless(1, "DP-1", Size::new(2560, 1440));
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(
            &MonitorAction::Added {
                monitor: mon1.clone(),
            }
            .into()
        ),
        Scope::All
    );
    let _ = app.update(
        MonitorAction::Added {
            monitor: mon1.clone(),
        }
        .into(),
    );
    assert_eq!(app.monitors().len(), 1);
    assert_eq!(app.window_count(), 1);
    assert_eq!(
        app.store()
            .get::<Monitors>()
            .and_then(|m| m.by_name("DP-1"))
            .map(|m| (m.width(), m.height())),
        Some((2560, 1440))
    );

    // Monitor 2 hot-plugs -> duplicated bar spawns on HDMI-A-1 as well.
    let mon2 = MonitorInfo::new_headless(2, "HDMI-A-1", Size::new(1920, 1080));
    let _ = app.update(MonitorAction::Added { monitor: mon2 }.into());
    assert_eq!(app.monitors().len(), 2);
    assert_eq!(app.window_count(), 2);

    // Updating Monitor 2 refreshes dimensions without duplicating again.
    let mon2_updated = MonitorInfo::new_headless(2, "HDMI-A-1", Size::new(1920, 1200));
    let _ = app.update(
        MonitorAction::Updated {
            monitor: mon2_updated,
        }
        .into(),
    );
    assert_eq!(app.window_count(), 2);
    assert_eq!(
        app.monitors().get(2).map(|m| (m.width(), m.height())),
        Some((1920, 1200))
    );

    // Single-monitor window pinned to DP-1 only spawns once.
    let mut ctx = ShellCtx::<(), DummyRenderer>::new(window::Id::unique());
    let single_id = ctx.open_layer_on(
        &mon1,
        layer_settings(Anchor::Top | Anchor::Right, LayerSize::px(300, 200)),
        SizingMode::Fixed,
        WindowBuilder::<(), (), (), DummyRenderer>::new(())
            .view(|_, _| dummy_element())
            .build(),
    );
    let _ = app.apply_cmds(ctx.take_cmds());
    assert_eq!(app.window_count(), 3);
    assert!(app.contains_window(single_id));

    // Monitor 2 unplugs -> removes Monitor 2 and its duplicated bar, keeping DP-1's bar + single window.
    let _ = app.update(MonitorAction::Removed { monitor_id: 2 }.into());
    assert_eq!(app.monitors().len(), 1);
    assert_eq!(app.window_count(), 2);
    assert!(app.contains_window(single_id));

    assert_eq!(
        *spawned_names.lock().unwrap(),
        vec![
            ("DP-1".to_string(), 2560, 1440),
            ("HDMI-A-1".to_string(), 1920, 1080),
        ]
    );
}

#[test]
fn monitor_filter_whitelist_and_blacklist() {
    use de_core::{MonitorAction, MonitorFilter, MonitorInfo};

    let only_spawned = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let except_spawned = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let only_cb = Arc::clone(&only_spawned);
    let except_cb = Arc::clone(&except_spawned);

    let (mut app, _) = ShellApp::<(), DummyRenderer>::boot(move |_store, ctx| {
        ctx.open_on_monitors(MonitorFilter::only(["DP-1"]), move |monitor, _store| {
            only_cb.lock().unwrap().push(monitor.name.clone());
            (
                layer_settings(Anchor::Top, LayerSize::fill_width(36)),
                SizingMode::Fixed,
                WindowBuilder::<(), (), (), DummyRenderer>::new(())
                    .view(|_, _| dummy_element())
                    .build(),
            )
        });

        ctx.open_on_monitors(
            MonitorFilter::except(["HDMI-A-1"]),
            move |monitor, _store| {
                except_cb.lock().unwrap().push(monitor.name.clone());
                (
                    layer_settings(Anchor::Bottom, LayerSize::fill_width(36)),
                    SizingMode::Fixed,
                    WindowBuilder::<(), (), (), DummyRenderer>::new(())
                        .view(|_, _| dummy_element())
                        .build(),
                )
            },
        );
    });

    let _ = app.update(
        MonitorAction::Added {
            monitor: MonitorInfo::new_headless(1, "DP-1", Size::new(2560, 1440)),
        }
        .into(),
    );
    let _ = app.update(
        MonitorAction::Added {
            monitor: MonitorInfo::new_headless(2, "HDMI-A-1", Size::new(1920, 1080)),
        }
        .into(),
    );
    let _ = app.update(
        MonitorAction::Added {
            monitor: MonitorInfo::new_headless(3, "eDP-1", Size::new(1920, 1200)),
        }
        .into(),
    );

    assert_eq!(*only_spawned.lock().unwrap(), vec!["DP-1"]);
    assert_eq!(*except_spawned.lock().unwrap(), vec!["DP-1", "eDP-1"]);
    assert_eq!(app.window_count(), 3);
}

#[test]
fn anchored_popup_lifecycle_auto_resize_and_try_into() {
    use de_core::wayland::{IcedNewPopupSettings, PixelSize, Position};
    use iced_core::Point;

    let booted = Arc::new(AtomicUsize::new(0));
    let booted_cb = Arc::clone(&booted);

    let (mut app, _) = ShellApp::<(), DummyRenderer>::boot(|_, _| {});
    let parent_id = window::Id::unique();

    let mut ctx = ShellCtx::<(), DummyRenderer>::new(parent_id);
    let popup_id = ctx.open_popup_anchored(
        Rectangle::new(Point::new(100.0, 6.0), Size::new(120.0, 32.0)),
        PixelSize::px(240, 140),
        SizingMode::AutoResize { max_size: None },
        WindowBuilder::<(), (), (), DummyRenderer>::new(())
            .on_boot(move |_, _, _| {
                booted_cb.fetch_add(1, Ordering::SeqCst);
                Task::none()
            })
            .view(|_, _| dummy_element())
            .build(),
    );
    let _ = app.apply_cmds(ctx.take_cmds());

    assert_eq!(booted.load(Ordering::SeqCst), 1);
    assert!(app.contains_window(popup_id));
    let meta = app.layer_meta(popup_id).unwrap();
    assert!(meta.is_popup());
    assert_eq!(meta.last_size, Some(Size::new(240, 140)));

    // AutoResize on popup updates cached size and deduplicates identical / zero sizes.
    let _ = app.update(
        WindowAction::Resized {
            window_id: popup_id,
            size: Size::new(260, 180),
        }
        .into(),
    );
    assert_eq!(
        app.layer_meta(popup_id).unwrap().last_size,
        Some(Size::new(260, 180))
    );
    let _ = app.update(
        WindowAction::Resized {
            window_id: popup_id,
            size: Size::new(0, 180),
        }
        .into(),
    );
    assert_eq!(
        app.layer_meta(popup_id).unwrap().last_size,
        Some(Size::new(260, 180))
    );

    // Compositor dismiss removes popup from registry.
    let _ = app.update(WindowAction::Closed { window_id: popup_id }.into());
    assert!(!app.contains_window(popup_id));

    // Verify TryInto<ExWlShellCustomActionWithId> for NewPopup and PopupReposition.
    let popup_settings = IcedNewPopupSettings::new(
        parent_id,
        PixelSize::px(240, 140),
        Position::new(100, 6),
        PixelSize::px(120, 32),
    );
    let converted: ExWlShellCustomActionWithId = ShellAction::NewPopup {
        id: popup_id,
        settings: popup_settings.clone(),
    }
    .pipe_into_root()
    .try_into()
    .unwrap();
    assert_eq!(converted.0, None);
    assert!(matches!(
        converted.1,
        ExWlShellCustomAction::NewPopUp { id, .. } if id == popup_id
    ));

    let converted: ExWlShellCustomActionWithId = ShellAction::PopupReposition {
        id: popup_id,
        settings: popup_settings,
    }
    .pipe_into_root()
    .try_into()
    .unwrap();
    assert_eq!(converted.0, Some(popup_id));
    assert!(matches!(
        converted.1,
        ExWlShellCustomAction::PopUpReposition { .. }
    ));
}

#[test]
fn every_non_shell_root_msg_redraws_all_windows() {
    use de_core::{ImageAction, MonitorAction, MonitorInfo};

    let id = window::Id::unique();
    let monitor = MonitorInfo::new_headless(1, "DP-1", Size::new(1920, 1080));

    let non_shell_msgs: Vec<RootMsg> = vec![
        RootMsg::window_event(id, 1u32),
        WindowAction::Resized {
            window_id: id,
            size: Size::new(100, 50),
        }
        .into(),
        WindowAction::Closed { window_id: id }.into(),
        MonitorAction::Added {
            monitor: monitor.clone(),
        }
        .into(),
        MonitorAction::Updated { monitor }.into(),
        MonitorAction::Removed { monitor_id: 1 }.into(),
        MonitorAction::WindowOutputChanged {
            window: id,
            output_id: Some(1),
        }
        .into(),
        ImageAction::Loaded {
            url: "https://example.com/a.png".into(),
            bytes: vec![1, 2, 3],
        }
        .into(),
        ImageAction::Failed {
            url: "https://example.com/a.png".into(),
            error: "offline".into(),
        }
        .into(),
        ImageAction::Prune.into(),
        RootMsg::StoreChanged,
    ];

    for msg in non_shell_msgs {
        // Exhaustive match (no wildcard): forces a compile error if a new RootMsg /
        // WindowAction / MonitorAction / ImageAction variant is added without checking this invariant.
        match &msg {
            RootMsg::Window(
                WindowAction::Message { .. }
                | WindowAction::Resized { .. }
                | WindowAction::Closed { .. },
            )
            | RootMsg::Monitor(
                MonitorAction::Added { .. }
                | MonitorAction::Updated { .. }
                | MonitorAction::Removed { .. }
                | MonitorAction::WindowOutputChanged { .. },
            )
            | RootMsg::Image(
                ImageAction::Loaded { .. } | ImageAction::Failed { .. } | ImageAction::Prune,
            )
            | RootMsg::StoreChanged => {}
            RootMsg::Shell(_) => unreachable!("list only contains non-shell messages"),
        }

        // Regression guard for iced_exwlshell 0.21.4 `extract_all()` + iced_widget `last_status`:
        // any non-shell RootMsg rebuilds every open window and MUST redraw Scope::All.
        assert_eq!(
            ShellApp::<(), DummyRenderer>::redraw_scope(&msg),
            Scope::All,
            "non-shell RootMsg {msg:?} must use Scope::All to avoid stale widget last_status"
        );
        assert!(
            TryInto::<ExWlShellCustomActionWithId>::try_into(msg).is_err(),
            "expected non-shell RootMsg to not convert into ExWlShellCustomActionWithId"
        );
    }
}
