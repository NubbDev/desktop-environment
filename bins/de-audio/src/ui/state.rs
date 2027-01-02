use de_ipc::{
    AudioStateSnapshot, ChannelFormat, ChannelKind, EndpointDirection, PluginDescriptor,
    PluginFormat,
};

/// Active top-level view in the `de-audio` mixer window.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveTab {
    #[default]
    Mixer,
    Plugins,
    Endpoints,
}

/// Inline form state for creating a new virtual channel.
#[derive(Debug, Default, Clone)]
pub(crate) struct NewChannelForm {
    pub open: bool,
    pub name: String,
    pub kind: ChannelKind,
    pub format: ChannelFormat,
}

/// Form state for saving a Pro Audio port-pair endpoint preset.
#[derive(Debug, Default, Clone)]
pub(crate) struct NewEndpointForm {
    pub name: String,
    pub selected_node: Option<String>,
    pub direction: EndpointDirection,
    pub selected_ports: Vec<String>,
}

/// All UI messages handled by [`super::AudioMixerApp`].
#[derive(Debug, Clone)]
pub(crate) enum UiMessage {
    Refresh,
    SyncPipeWire,
    SnapshotLoaded {
        result: Result<AudioStateSnapshot, String>,
    },
    SwitchTab {
        tab: ActiveTab,
    },
    // New channel form
    ToggleNewChannelForm,
    NewChannelNameChanged {
        value: String,
    },
    NewChannelKindSelected {
        kind: ChannelKind,
    },
    NewChannelFormatSelected {
        format: ChannelFormat,
    },
    SubmitNewChannel,
    DeleteChannel {
        id: String,
    },
    MoveChannel {
        from: usize,
        to: usize,
    },
    // Channel mixer controls
    SetVolumePreview {
        channel_id: String,
        volume: f32,
    },
    CommitVolume {
        channel_id: String,
    },
    ToggleMute {
        channel_id: String,
        muted: bool,
    },
    SelectChannelEndpoint {
        channel_id: String,
        endpoint_name: Option<String>,
    },
    RouteClient {
        client_selector: String,
        channel_id: String,
    },
    UnrouteClient {
        client_selector: String,
        channel_id: String,
    },
    SetAppRoute {
        app_name: String,
        kind: ChannelKind,
        channel_id: String,
    },
    RemoveAppRoute {
        app_name: String,
        kind: ChannelKind,
    },
    // Linear plugin chain & catalog controls
    SelectPluginChannel {
        channel_id: String,
    },
    PluginSearchChanged {
        value: String,
    },
    TogglePluginPathsDrawer,
    NewPluginPathChanged {
        value: String,
    },
    NewPluginPathFormatSelected {
        format: PluginFormat,
    },
    AddPluginPath,
    RemovePluginPath {
        format: PluginFormat,
        path: String,
    },
    RescanPlugins,
    SavePluginStates,
    AddPlugin {
        channel_id: String,
        plugin: PluginDescriptor,
    },
    TogglePluginGui {
        channel_id: String,
        index: usize,
        currently_open: bool,
    },
    TogglePluginBypass {
        channel_id: String,
        index: usize,
        bypassed: bool,
    },
    MovePlugin {
        channel_id: String,
        from: usize,
        to: usize,
    },
    RemovePlugin {
        channel_id: String,
        index: usize,
    },
    // Pro Audio endpoint manager
    EndpointNameChanged {
        value: String,
    },
    SelectHardwareNode {
        node_name: String,
        direction: EndpointDirection,
    },
    ToggleEndpointPort {
        port: String,
    },
    SaveEndpoint,
    DeleteEndpoint {
        name: String,
    },
}
