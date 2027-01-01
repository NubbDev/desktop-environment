use std::collections::HashMap;

use zbus::zvariant::{OwnedValue, Structure, Value};
use zbus::{Connection, Proxy};

const DBUSMENU_IFACE: &str = "com.canonical.dbusmenu";

/// A single actionable entry or separator from an app's `com.canonical.dbusmenu` tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayMenuItem {
    pub id: i32,
    pub label: String,
    pub enabled: bool,
    pub is_separator: bool,
    pub checked: Option<bool>,
    pub depth: u8,
}

type RawLayoutNode = (i32, HashMap<String, OwnedValue>, Vec<OwnedValue>);

/// Fetches the flattened visible menu entries for a tray item over `com.canonical.dbusmenu`.
pub async fn fetch_menu(service: &str, menu_path: &str) -> zbus::Result<Vec<TrayMenuItem>> {
    let conn = Connection::session().await?;
    let proxy = Proxy::new(&conn, service, menu_path, DBUSMENU_IFACE).await?;

    // Notify Electron/GTK/Qt apps before reading so dynamic menu items are populated.
    let _ = proxy.call::<_, _, bool>("AboutToShow", &(0i32,)).await;

    let props: Vec<&str> = vec![
        "label",
        "enabled",
        "visible",
        "type",
        "toggle-type",
        "toggle-state",
    ];
    let (_revision, root): (u32, RawLayoutNode) = proxy
        .call("GetLayout", &(0i32, -1i32, props))
        .await?;

    let mut items = Vec::new();
    collect_children(&root.2, 0, &mut items);
    Ok(items)
}

/// Sends a `"clicked"` event for `item_id` to an app's `com.canonical.dbusmenu` object.
pub async fn click_menu_item(service: &str, menu_path: &str, item_id: i32) -> zbus::Result<()> {
    let conn = Connection::session().await?;
    let proxy = Proxy::new(&conn, service, menu_path, DBUSMENU_IFACE).await?;
    let data = Value::from("");
    proxy
        .call_noreply("Event", &(item_id, "clicked", data, 0u32))
        .await
}

fn collect_children(raw_children: &[OwnedValue], depth: u8, out: &mut Vec<TrayMenuItem>) {
    for raw in raw_children {
        let Some((id, props, children)) = decode_node(raw) else {
            continue;
        };

        let visible = props
            .get("visible")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(true);
        if !visible {
            continue;
        }

        let is_separator = props
            .get("type")
            .and_then(|v| String::try_from(v.clone()).ok())
            .is_some_and(|t| t == "separator");

        let enabled = props
            .get("enabled")
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(true);

        let raw_label = props
            .get("label")
            .and_then(|v| String::try_from(v.clone()).ok())
            .unwrap_or_default();
        let label = strip_mnemonics(&raw_label);

        let has_toggle = props
            .get("toggle-type")
            .and_then(|v| String::try_from(v.clone()).ok())
            .is_some_and(|t| !t.is_empty());
        let checked = has_toggle.then(|| {
            props
                .get("toggle-state")
                .and_then(|v| i32::try_from(v.clone()).ok())
                .is_some_and(|s| s == 1)
        });

        if is_separator || !label.is_empty() {
            out.push(TrayMenuItem {
                id,
                label,
                enabled,
                is_separator,
                checked,
                depth,
            });
        }

        if !children.is_empty() && depth < 3 {
            collect_children(&children, depth + 1, out);
        }
    }
}

fn decode_node(val: &OwnedValue) -> Option<RawLayoutNode> {
    let structure = Structure::try_from(val.clone()).ok()?;
    let mut fields = structure.into_fields().into_iter();
    let id = i32::try_from(fields.next()?.try_to_owned().ok()?).ok()?;
    let props = HashMap::<String, OwnedValue>::try_from(fields.next()?.try_to_owned().ok()?).ok()?;
    let children = Vec::<OwnedValue>::try_from(fields.next()?.try_to_owned().ok()?).ok()?;
    Some((id, props, children))
}

fn strip_mnemonics(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                out.push('_');
                chars.next();
            }
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}
