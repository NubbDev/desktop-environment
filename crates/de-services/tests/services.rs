use std::time::{Duration, Instant};

use de_services::hyprland::RawEvent;
use de_services::{ClockState, SpotifyState, WorkspaceEvent, WorkspaceInfo, Workspaces};

#[test]
fn clock_state_formats_12h_and_date() {
    let clock = ClockState::now();
    assert!(clock.time_12h.ends_with(" AM") || clock.time_12h.ends_with(" PM"));
    assert!(!clock.date_label.is_empty());
}

#[test]
fn workspaces_apply_snapshot_and_deltas_per_monitor() {
    let mut ws = Workspaces::new();
    ws.apply(WorkspaceEvent::Snapshot {
        workspaces: vec![
            WorkspaceInfo {
                id: 3,
                name: "3".into(),
                monitor: "DP-1".into(),
                position: 0,
                is_active: false,
                windows: 1,
            },
            WorkspaceInfo {
                id: 1,
                name: "1".into(),
                monitor: "DP-1".into(),
                position: 0,
                is_active: true,
                windows: 2,
            },
            WorkspaceInfo {
                id: 2,
                name: "2".into(),
                monitor: "HDMI-A-1".into(),
                position: 0,
                is_active: true,
                windows: 1,
            },
        ],
    });

    let dp1: Vec<i32> = ws.for_monitor("DP-1").iter().map(|w| w.id).collect();
    assert_eq!(dp1, vec![1, 3]);
    assert!(ws.get(1).unwrap().is_active);
    assert!(!ws.get(3).unwrap().is_active);

    ws.apply(WorkspaceEvent::Switched {
        id: 3,
        monitor: "DP-1".into(),
    });
    assert!(!ws.get(1).unwrap().is_active);
    assert!(ws.get(3).unwrap().is_active);
    // HDMI-A-1 active workspace unaffected by switch on DP-1.
    assert!(ws.get(2).unwrap().is_active);

    ws.apply(WorkspaceEvent::Renamed {
        id: 3,
        name: "code".into(),
    });
    assert_eq!(ws.get(3).unwrap().name, "code");

    ws.apply(WorkspaceEvent::Moved {
        id: 3,
        monitor: "HDMI-A-1".into(),
    });
    assert_eq!(ws.for_monitor("DP-1").len(), 1);
    assert_eq!(ws.for_monitor("HDMI-A-1").len(), 2);

    ws.apply(WorkspaceEvent::Removed { id: 3 });
    assert!(ws.get(3).is_none());
}

#[test]
fn hyprland_raw_event_parses_workspace_events_and_skips_ignored() {
    assert_eq!(
        "workspacev2>>2,code\n".parse::<RawEvent>().unwrap(),
        RawEvent::WorkspaceSwitched { id: 2 }
    );
    assert_eq!(
        "focusedmonv2>>DP-1,4\n".parse::<RawEvent>().unwrap(),
        RawEvent::MonitorFocused {
            name: "DP-1".into(),
            workspace_id: 4,
        }
    );
    assert_eq!(
        "moveworkspacev2>>3,code,HDMI-A-1\n"
            .parse::<RawEvent>()
            .unwrap(),
        RawEvent::WorkspaceMoved {
            id: Some(3),
            monitor: "HDMI-A-1".into(),
        }
    );
    assert_eq!(
        "moveworkspacev2>>special:magic,magic,DP-1\n"
            .parse::<RawEvent>()
            .unwrap(),
        RawEvent::WorkspaceMoved {
            id: None,
            monitor: "DP-1".into(),
        }
    );
    assert_eq!(
        "renameworkspace>>2,web\n".parse::<RawEvent>().unwrap(),
        RawEvent::WorkspaceRenamed {
            id: 2,
            name: "web".into(),
        }
    );
    assert_eq!(
        "windowtitlev2>>0x1234,Firefox\n"
            .parse::<RawEvent>()
            .unwrap(),
        RawEvent::Ignored
    );
}

#[test]
fn spotify_state_estimates_position_when_playing_and_freezes_when_paused() {
    let t0 = Instant::now();
    let mut state = SpotifyState {
        track_id: "abc".into(),
        title: "Track".into(),
        artists: vec!["Artist".into()],
        album: Some("Album".into()),
        art_url: None,
        duration: Duration::from_secs(100),
        is_playing: true,
        position: Duration::from_secs(20),
        synced_at: t0,
    };

    assert_eq!(state.primary_artist(), Some("Artist"));
    assert_eq!(
        state.estimated_position(t0 + Duration::from_secs(15)),
        Duration::from_secs(35)
    );
    // Clamps to duration if elapsed exceeds track length.
    assert_eq!(
        state.estimated_position(t0 + Duration::from_secs(500)),
        Duration::from_secs(100)
    );
    assert!((state.progress(t0 + Duration::from_secs(30)) - 0.5).abs() < 1e-4);

    // Freezes when paused.
    state.is_playing = false;
    assert_eq!(
        state.estimated_position(t0 + Duration::from_secs(40)),
        Duration::from_secs(20)
    );
}
