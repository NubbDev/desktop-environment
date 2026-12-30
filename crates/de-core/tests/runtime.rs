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
    let _ = app.update(WindowAction::Resized(id_a, Size::new(240, 90)).into());
    assert_eq!(
        app.layer_meta(id_a).unwrap().last_size,
        Some(Size::new(240, 90))
    );

    // WindowAction::Closed removes the window from the registry.
    let _ = app.update(WindowAction::Closed(child_id).into());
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
        Scope::Window(id)
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&WindowAction::Resized(id, Size::new(10, 10)).into()),
        Scope::None
    );
    assert_eq!(
        ShellApp::<(), DummyRenderer>::redraw_scope(&WindowAction::Closed(id).into()),
        Scope::None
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
        TryInto::<ExWlShellCustomActionWithId>::try_into(RootMsg::from(WindowAction::Resized(
            id,
            Size::new(10, 10)
        )))
        .is_err()
    );
    assert!(
        TryInto::<ExWlShellCustomActionWithId>::try_into(RootMsg::from(WindowAction::Closed(id)))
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
