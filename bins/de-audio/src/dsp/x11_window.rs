use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConfigureWindowAux, ConnectionExt, CreateWindowAux,
    EventMask, PropMode, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// On-demand floating X11/XWayland window hosting a native CLAP/VST3 plugin editor GUI.
pub(crate) struct X11EditorWindow {
    conn: RustConnection,
    window: u32,
    wm_delete_window: u32,
}

impl X11EditorWindow {
    pub(crate) fn open(title: &str, width: u16, height: u16) -> Result<Self, String> {
        let (conn, screen_num) =
            x11rb::connect(None).map_err(|err| format!("X11/XWayland connect failed: {err}"))?;
        let screen = &conn.setup().roots[screen_num];
        let window = conn
            .generate_id()
            .map_err(|err| format!("X11 generate_id failed: {err}"))?;

        let aux = CreateWindowAux::new()
            .background_pixel(screen.black_pixel)
            .event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY);

        conn.create_window(
            x11rb::COPY_DEPTH_FROM_PARENT,
            window,
            screen.root,
            0,
            0,
            width.max(320),
            height.max(200),
            0,
            WindowClass::INPUT_OUTPUT,
            0,
            &aux,
        )
        .map_err(|err| format!("X11 create_window failed: {err}"))?;

        // Set window title.
        let _ = conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title.as_bytes(),
        );

        // Request floating dialog semantics for Hyprland / Wayland WMs.
        if let Ok(wm_type) = intern_atom(&conn, b"_NET_WM_WINDOW_TYPE")
            && let Ok(dialog_type) = intern_atom(&conn, b"_NET_WM_WINDOW_TYPE_DIALOG")
        {
            let _ = conn.change_property32(
                PropMode::REPLACE,
                window,
                wm_type,
                AtomEnum::ATOM,
                &[dialog_type],
            );
        }

        // Intercept window close button so we cleanly hide/destroy the editor without killing audio.
        let wm_protocols = intern_atom(&conn, b"WM_PROTOCOLS").unwrap_or(0);
        let wm_delete_window = intern_atom(&conn, b"WM_DELETE_WINDOW").unwrap_or(0);
        if wm_protocols != 0 && wm_delete_window != 0 {
            let _ = conn.change_property32(
                PropMode::REPLACE,
                window,
                wm_protocols,
                AtomEnum::ATOM,
                &[wm_delete_window],
            );
        }

        let _ = conn.change_window_attributes(
            window,
            &ChangeWindowAttributesAux::new()
                .event_mask(EventMask::EXPOSURE | EventMask::STRUCTURE_NOTIFY),
        );
        let _ = conn.map_window(window);
        let _ = conn.flush();

        Ok(Self {
            conn,
            window,
            wm_delete_window,
        })
    }

    pub(crate) fn xid(&self) -> u64 {
        u64::from(self.window)
    }

    pub(crate) fn resize(&self, width: u32, height: u32) {
        let _ = self.conn.configure_window(
            self.window,
            &ConfigureWindowAux::new().width(width).height(height),
        );
        let _ = self.conn.flush();
    }

    /// Pumps pending X11 events; returns `true` if the user closed the editor window.
    pub(crate) fn poll_closed(&self) -> bool {
        while let Ok(Some(event)) = self.conn.poll_for_event() {
            if let Event::ClientMessage(msg) = event
                && msg.data.as_data32()[0] == self.wm_delete_window
            {
                return true;
            }
            if matches!(event, Event::DestroyNotify(_)) {
                return true;
            }
        }
        false
    }
}

impl Drop for X11EditorWindow {
    fn drop(&mut self) {
        let _ = self.conn.destroy_window(self.window);
        let _ = self.conn.flush();
    }
}

fn intern_atom(conn: &RustConnection, name: &[u8]) -> Result<u32, String> {
    conn.intern_atom(false, name)
        .map_err(|e| e.to_string())?
        .reply()
        .map(|r| r.atom)
        .map_err(|e| e.to_string())
}
