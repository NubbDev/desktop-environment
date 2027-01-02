mod config;
mod daemon;
mod dsp;
mod pipewire;
mod plugins;
mod ui;

use std::env;
use std::process::ExitCode;

use de_ipc::{
    AudioCommand, AudioReply, AudioStateSnapshot, ChannelFormat, ChannelKind, EndpointDirection,
    IpcClient, PortPair,
};

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let args: Vec<String> = env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str);

    // Default (no args) or `de-audio gui` launches the Iced desktop mixer window.
    if matches!(cmd, None | Some("gui")) {
        return match ui::run_gui() {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("de-audio GUI error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        eprintln!("failed to initialize async runtime");
        return ExitCode::FAILURE;
    };

    rt.block_on(run_subcommand(&args))
}

async fn run_subcommand(args: &[String]) -> ExitCode {
    let cmd = args[0].as_str();

    if cmd == "daemon" {
        return match daemon::run_daemon().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("de-audio daemon error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    if cmd == "help" || cmd == "-h" || cmd == "--help" {
        print_usage();
        return ExitCode::SUCCESS;
    }

    // `devices` works even without the daemon running by inspecting `pw-dump` directly.
    if cmd == "devices" {
        return match pipewire::dump::inspect_graph().await {
            Ok(graph) => {
                print_devices(&graph.hardware_nodes, &graph.client_streams);
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("failed to inspect PipeWire graph: {err}");
                ExitCode::FAILURE
            }
        };
    }

    match run_cli(args).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

async fn run_cli(args: &[String]) -> Result<(), String> {
    let mut client = IpcClient::connect_service("audio")
        .await
        .map_err(|err| format!("could not connect to de-audio daemon: {err}"))?;

    let reply: AudioReply = match args[0].as_str() {
        "ping" => client.request(&AudioCommand::Ping).await,
        "status" => client.request(&AudioCommand::GetState).await,
        "sync" => client.request(&AudioCommand::SyncPipeWire).await,
        "channel" => run_channel_cmd(&mut client, &args[1..]).await?,
        "endpoint" => run_endpoint_cmd(&mut client, &args[1..]).await?,
        "connect" => {
            let channel_id = args
                .get(1)
                .ok_or("usage: de-audio connect <channel_id> <endpoint_name|none>")?
                .clone();
            let raw_target = args
                .get(2)
                .ok_or("usage: de-audio connect <channel_id> <endpoint_name|none>")?;
            let endpoint_name = if raw_target == "none" {
                None
            } else {
                Some(raw_target.clone())
            };
            client
                .request(&AudioCommand::SetChannelEndpoint {
                    channel_id,
                    endpoint_name,
                })
                .await
        }
        "route" => {
            let client_node = args
                .get(1)
                .ok_or("usage: de-audio route <client_node> <channel_id>")?
                .clone();
            let channel_id = args
                .get(2)
                .ok_or("usage: de-audio route <client_node> <channel_id>")?
                .clone();
            client
                .request(&AudioCommand::RouteClient {
                    client_node,
                    channel_id,
                })
                .await
        }
        "unroute" => {
            let client_node = args
                .get(1)
                .ok_or("usage: de-audio unroute <client_node> <channel_id>")?
                .clone();
            let channel_id = args
                .get(2)
                .ok_or("usage: de-audio unroute <client_node> <channel_id>")?
                .clone();
            client
                .request(&AudioCommand::UnrouteClient {
                    client_node,
                    channel_id,
                })
                .await
        }
        "volume" => {
            let channel_id = args
                .get(1)
                .ok_or("usage: de-audio volume <channel_id> <0.0..2.0>")?
                .clone();
            let volume: f32 = args
                .get(2)
                .ok_or("usage: de-audio volume <channel_id> <0.0..2.0>")?
                .parse()
                .map_err(|_| "volume must be a number (e.g. 0.85)")?;
            client
                .request(&AudioCommand::SetVolume { channel_id, volume })
                .await
        }
        "mute" => {
            let channel_id = args
                .get(1)
                .ok_or("usage: de-audio mute <channel_id> <on|off>")?
                .clone();
            let muted = match args.get(2).map(String::as_str) {
                Some("on" | "true" | "1") => true,
                Some("off" | "false" | "0") => false,
                _ => return Err("usage: de-audio mute <channel_id> <on|off>".into()),
            };
            client
                .request(&AudioCommand::SetMuted { channel_id, muted })
                .await
        }
        other => return Err(format!("unknown subcommand `{other}` (run `de-audio --help`)")),
    }
    .map_err(|err| format!("IPC error: {err}"))?;

    match reply {
        AudioReply::Ok => println!("ok"),
        AudioReply::Pong => println!("pong"),
        AudioReply::State { snapshot } => print_status(&snapshot),
        AudioReply::Error { message } => return Err(message),
    }
    Ok(())
}

async fn run_channel_cmd(
    client: &mut IpcClient,
    args: &[String],
) -> Result<Result<AudioReply, de_ipc::IpcError>, String> {
    match args.first().map(String::as_str) {
        Some("add") => {
            let name = args
                .get(1)
                .ok_or("usage: de-audio channel add <name> [--kind playback|capture] [--format mono|stereo]")?
                .clone();
            let mut kind = ChannelKind::Playback;
            let mut format = ChannelFormat::Stereo;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--kind" => {
                        i += 1;
                        kind = match args.get(i).map(String::as_str) {
                            Some("playback") => ChannelKind::Playback,
                            Some("capture") => ChannelKind::Capture,
                            _ => return Err("--kind must be `playback` or `capture`".into()),
                        };
                    }
                    "--format" => {
                        i += 1;
                        format = match args.get(i).map(String::as_str) {
                            Some("mono") => ChannelFormat::Mono,
                            Some("stereo") => ChannelFormat::Stereo,
                            _ => return Err("--format must be `mono` or `stereo`".into()),
                        };
                    }
                    flag => return Err(format!("unknown flag `{flag}`")),
                }
                i += 1;
            }
            Ok(client
                .request(&AudioCommand::CreateChannel { name, kind, format })
                .await)
        }
        Some("rm") => {
            let id = args
                .get(1)
                .ok_or("usage: de-audio channel rm <id>")?
                .clone();
            Ok(client.request(&AudioCommand::DeleteChannel { id }).await)
        }
        _ => Err("usage: de-audio channel <add|rm> ...".into()),
    }
}

async fn run_endpoint_cmd(
    client: &mut IpcClient,
    args: &[String],
) -> Result<Result<AudioReply, de_ipc::IpcError>, String> {
    match args.first().map(String::as_str) {
        Some("add") => {
            let name = args
                .get(1)
                .ok_or("usage: de-audio endpoint add <name> <node_name> <port1,port2> [--dir output|input]")?
                .clone();
            let node_name = args
                .get(2)
                .ok_or("usage: de-audio endpoint add <name> <node_name> <port1,port2> [--dir output|input]")?
                .clone();
            let ports: Vec<String> = args
                .get(3)
                .ok_or("usage: de-audio endpoint add <name> <node_name> <port1,port2> [--dir output|input]")?
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            let mut direction = EndpointDirection::Output;
            let mut i = 4;
            while i < args.len() {
                if args[i] == "--dir" {
                    i += 1;
                    direction = match args.get(i).map(String::as_str) {
                        Some("output") => EndpointDirection::Output,
                        Some("input") => EndpointDirection::Input,
                        _ => return Err("--dir must be `output` or `input`".into()),
                    };
                } else {
                    return Err(format!("unknown flag `{}`", args[i]));
                }
                i += 1;
            }
            let endpoint = PortPair {
                name,
                node_name,
                direction,
                ports,
            };
            Ok(client.request(&AudioCommand::SaveEndpoint { endpoint }).await)
        }
        Some("rm") => {
            let name = args
                .get(1)
                .ok_or("usage: de-audio endpoint rm <name>")?
                .clone();
            Ok(client.request(&AudioCommand::DeleteEndpoint { name }).await)
        }
        _ => Err("usage: de-audio endpoint <add|rm> ...".into()),
    }
}

fn print_status(state: &AudioStateSnapshot) {
    println!("=== Virtual Channels ({}) ===", state.channels.len());
    for ch in &state.channels {
        let mute_tag = if ch.muted { " [MUTED]" } else { "" };
        let target = ch.target_endpoint.as_deref().unwrap_or("(unconnected)");
        println!(
            "  {} ({:?}/{:?})  node={}  vol={:.0}%{}  endpoint={}  plugins={}",
            ch.id,
            ch.kind,
            ch.format,
            ch.pw_node_name(),
            ch.volume * 100.0,
            mute_tag,
            target,
            ch.plugins.len()
        );
    }

    println!("\n=== Saved Port-Pair Endpoints ({}) ===", state.endpoints.len());
    for ep in &state.endpoints {
        println!(
            "  {} ({:?}) -> {} [{}]",
            ep.name,
            ep.direction,
            ep.node_name,
            ep.ports.join(", ")
        );
    }

    println!("\n=== Active Client Streams ({}) ===", state.client_streams.len());
    for s in &state.client_streams {
        println!("  {} ({})  node={}", s.app_name, s.media_class, s.node_name);
    }
}

fn print_devices(
    hardware: &[de_ipc::HardwareNodeInfo],
    streams: &[de_ipc::ClientStreamInfo],
) {
    println!("=== Physical Hardware Nodes ({}) ===", hardware.len());
    for hw in hardware {
        println!("  [{}] {} ({})", hw.id, hw.description, hw.media_class);
        println!("      node.name : {}", hw.node_name);
        if !hw.input_ports.is_empty() {
            println!("      in  ports : {}", hw.input_ports.join(", "));
        }
        if !hw.output_ports.is_empty() {
            println!("      out ports : {}", hw.output_ports.join(", "));
        }
    }

    println!("\n=== Active Client Streams ({}) ===", streams.len());
    for s in streams {
        println!("  [{}] {} ({})", s.id, s.app_name, s.media_class);
        println!("      node.name : {}", s.node_name);
        if !s.output_ports.is_empty() {
            println!("      out ports : {}", s.output_ports.join(", "));
        }
        if !s.input_ports.is_empty() {
            println!("      in  ports : {}", s.input_ports.join(", "));
        }
    }
}

fn print_usage() {
    println!(
        "\
de-audio — App-owned PipeWire Virtual Audio Router & VST/CLAP Hub

USAGE:
  de-audio [gui]
  de-audio daemon
  de-audio devices
  de-audio status | ping | sync
  de-audio channel add <name> [--kind playback|capture] [--format mono|stereo]
  de-audio channel rm <id>
  de-audio endpoint add <name> <node_name> <port1,port2> [--dir output|input]
  de-audio endpoint rm <name>
  de-audio connect <channel_id> <endpoint_name|none>
  de-audio route <client_node> <channel_id>
  de-audio unroute <client_node> <channel_id>
  de-audio volume <channel_id> <0.0..2.0>
  de-audio mute <channel_id> <on|off>"
    );
}
