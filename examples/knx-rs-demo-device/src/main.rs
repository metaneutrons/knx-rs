// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Fabian Schmieder

//! KNX demo device — demonstrates the full knx-rs stack.
//!
//! An ETS-programmable KNX IP device with 4 group objects:
//! - GO 1: Temperature sensor (DPT 9.001) — publishes simulated value every 5s
//! - GO 2: Switch (DPT 1.001) — receives on/off from bus
//! - GO 3: Dimmer (DPT 5.001) — receives percentage from bus
//! - GO 4: Display text (DPT 16.001) — receives string from bus
//!
//! Usage: `knx-demo-device [--address 1.1.10] [--device-name "My Device Name"
//! --device-serial 019e:00000000 --mac-address 52:54:00:24:27:ba]`

use std::net::Ipv4Addr;

use knx_rs_core::dpt::DptValue;
use knx_rs_core::knxip::dib::KnxMedium;
use knx_rs_core::knxip::srp::MAC_ADDRESS_DATA_LEN;
use knx_rs_device::bau::Bau;
use knx_rs_device::group_object::ComFlag;
use knx_rs_ip::DeviceDescription;
use knx_rs_ip::tunnel_server::{DeviceServer, ServerEvent};

use knx_rs_demo_device::create_demo_bau;

fn log_updated_group_objects(bau: &mut Bau) {
    while let Some(asap) = bau.group_objects_mut().next_updated() {
        if let Some(go) = bau.group_objects().get(asap) {
            match asap {
                1 => {
                    if let Some(temp) = go.value().ok().and_then(|v| v.as_f64()) {
                        tracing::info!(
                            ga = "1/0/1",
                            value = format!("{temp:.1}°C"),
                            "Temperature updated"
                        );
                    }
                }
                2 => {
                    if let Some(on) = go.value().ok().and_then(|v| v.as_bool()) {
                        tracing::info!(
                            ga = "1/0/2",
                            state = if on { "ON" } else { "OFF" },
                            "Switch updated"
                        );
                    }
                }
                3 => {
                    if let Some(val) = go.value().ok().and_then(|v| v.as_f64()) {
                        tracing::info!(
                            ga = "1/0/3",
                            percent = format!("{val:.0}%"),
                            "Dimmer updated"
                        );
                    }
                }
                4 => {
                    if let Some(text) = go.value().ok().and_then(|v| v.as_str().map(String::from)) {
                        tracing::info!(ga = "1/0/4", text, "Display text updated");
                    }
                }
                _ => {}
            }
        }
        if let Some(go) = bau.group_objects_mut().get_mut(asap) {
            go.set_comm_flag(ComFlag::Ok);
        }
    }
}

async fn flush_outgoing(bau: &mut Bau, server: &DeviceServer) {
    bau.poll(0);
    while let Some(frame) = bau.next_outgoing_frame() {
        if let Err(e) = server.send_frame(frame).await {
            tracing::warn!(error = %e, "Failed to send frame");
        }
    }
}

fn get_arg<T, P>(args: &[String], arg_name: &str, default: T, parse: P) -> T
where
    P: FnOnce(&str) -> T,
{
    args.windows(2)
        .find(|w| w[0] == arg_name)
        .map_or(default, |w| parse(&w[1]))
}

fn parse_address(s: &str) -> u16 {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() == 3 {
        let area: u16 = parts[0].parse().unwrap_or(15);
        let line: u16 = parts[1].parse().unwrap_or(15);
        let device: u16 = parts[2].parse().unwrap_or(255);
        (area << 12) | (line << 8) | device
    } else {
        0xFFFF
    }
}

fn parse_mac_address(str: &str) -> Option<[u8; MAC_ADDRESS_DATA_LEN]> {
    str.split(':')
        .filter_map(|hex| u8::from_str_radix(hex, 16).ok())
        .collect::<Vec<u8>>()
        .as_array()
        .copied()
}

fn parse_device_serial(str: &str) -> Option<[u8; 6]> {
    if str.len() != 13 && &str[4..4] != ":" {
        return None;
    }
    let mut result = [0u8; 6];
    let mut j = 0;
    for (i, item) in result.iter_mut().enumerate() {
        *item = u8::from_str_radix(
            &str[j..{
                j += 2;
                j
            }],
            16,
        )
        .ok()?;
        if i == 1 {
            j += 1;
        }
    }
    Some(result)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let address = get_arg(&args, "--address", 0xFFFF, parse_address);
    let device_name = get_arg(&args, "--device-name", None, |str| Some(str.to_owned()));
    let mac_address = get_arg(&args, "--mac-address", None, parse_mac_address);
    let device_serial = get_arg(&args, "--device-serial", None, parse_device_serial);

    let mut bau = create_demo_bau(address);

    tracing::info!(
        address = %bau.individual_address(),
        "KNX demo device starting"
    );
    tracing::info!("  GO 1: Temperature (1/0/1, DPT 9.001) — publishes every 5s");
    tracing::info!("  GO 2: Switch      (1/0/2, DPT 1.001) — receives on/off");
    tracing::info!("  GO 3: Dimmer      (1/0/3, DPT 5.001) — receives percentage");
    tracing::info!("  GO 4: Text        (1/0/4, DPT 16.001) — receives string");

    let server = if let Some(device_name) = device_name
        && let Some(mac_address) = mac_address
        && let Some(device_serial) = device_serial
    {
        let mut description = DeviceDescription::new(
            device_name,
            bau.individual_address(),
            device_serial,
            mac_address,
        );
        description.medium = KnxMedium::Ip;
        DeviceServer::start_with(Ipv4Addr::UNSPECIFIED, description).await?
    } else {
        DeviceServer::start(Ipv4Addr::UNSPECIFIED).await?
    };
    tracing::info!("Device server listening on port 3671");

    let mut temp_interval = tokio::time::interval(tokio::time::Duration::from_secs(5));
    let mut phase = 0.0_f64;
    let mut server = server;

    loop {
        tokio::select! {
            Some(event) = server.recv() => {
                match event {
                    ServerEvent::TunnelFrame(frame) | ServerEvent::RoutingFrame(frame) => {
                        tracing::debug!(
                            src = %frame.source_address(),
                            dst = %frame.destination_address(),
                            "Received frame"
                        );
                        bau.process_frame(&frame, 0);
                        log_updated_group_objects(&mut bau);
                        flush_outgoing(&mut bau, &server).await;
                    }
                }
            }

            _ = temp_interval.tick() => {
                let temp = 4.0_f64.mul_add(libm::sin(phase), 22.0);
                phase = (phase + 0.2) % std::f64::consts::TAU;
                if let Some(go) = bau.group_objects_mut().get_mut(1) {
                    let _ = go.set_value(&DptValue::Float(temp));
                }
                flush_outgoing(&mut bau, &server).await;
                tracing::info!(temp = format!("{temp:.1}°C"), ga = "1/0/1", "Publishing temperature");
            }
        }
    }
}
