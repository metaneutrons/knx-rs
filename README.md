# knx-rs

[![CI](https://github.com/metaneutrons/knx-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/metaneutrons/knx-rs/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
[![MSRV: 1.96](https://img.shields.io/badge/MSRV-1.96-orange.svg)](https://blog.rust-lang.org/2026/05/28/Rust-1.96.0.html)
[![no_std](https://img.shields.io/badge/no__std-compatible-green.svg)](https://docs.rust-embedded.org/book/)

A platform-independent KNX protocol stack in Rust — for embedded devices, servers, and everything in between.

## Toolchain support

The minimum supported Rust version (MSRV) is **1.96**. The project targets a
rolling window of stable Rust minus four releases, reviewed with each minor
crate release. MSRV increases are made only in minor releases and documented
in the changelog. CI verifies every workspace crate against the MSRV.

## Crates

| Crate | Version | Docs | `no_std` | Description |
|-------|---------|------|----------|-------------|
| [knx-rs-core](knx-rs-core/) | [![crates.io](https://img.shields.io/crates/v/knx-rs-core.svg)](https://crates.io/crates/knx-rs-core) | [![docs.rs](https://img.shields.io/docsrs/knx-rs-core)](https://docs.rs/knx-rs-core) | ✅ | Protocol types, CEMI frames, DPT conversions, KNXnet/IP frame types |
| [knx-rs-ip](knx-rs-ip/) | [![crates.io](https://img.shields.io/crates/v/knx-rs-ip.svg)](https://crates.io/crates/knx-rs-ip) | [![docs.rs](https://img.shields.io/docsrs/knx-rs-ip)](https://docs.rs/knx-rs-ip) | ❌ | Async KNXnet/IP tunnel, router, discovery, and device server (tokio) |
| [knx-rs-device](knx-rs-device/) | [![crates.io](https://img.shields.io/crates/v/knx-rs-device.svg)](https://crates.io/crates/knx-rs-device) | [![docs.rs](https://img.shields.io/docsrs/knx-rs-device)](https://docs.rs/knx-rs-device) | ✅ | KNX device stack — group objects, ETS programming, BAU |
| [knx-rs-tp](knx-rs-tp/) | [![crates.io](https://img.shields.io/crates/v/knx-rs-tp.svg)](https://crates.io/crates/knx-rs-tp) | [![docs.rs](https://img.shields.io/docsrs/knx-rs-tp)](https://docs.rs/knx-rs-tp) | ✅ | TP-UART data link layer for embedded targets *(WIP)* |
| [knx-rs-prod](knx-rs-prod/) | [![crates.io](https://img.shields.io/crates/v/knx-rs-prod.svg)](https://crates.io/crates/knx-rs-prod) | [![docs.rs](https://img.shields.io/docsrs/knx-rs-prod)](https://docs.rs/knx-rs-prod) | ❌ | `.knxprod` builder — registration hash, split, RSA signing (bring your own ETS key), and package |

## ⚠️ Migrating from 0.13 to 0.14

**0.14.0 changes the behaviour of the DPT codec in `knx-rs-core`.** Most of it compiles
unchanged and fails or differs at run time, so read the list before upgrading. Cargo treats
each `0.x` minor as a breaking boundary, so a `"0.13"` dependency will *not* pick up `0.14`
automatically. Upgrade all knx-rs crates together: `knx-rs-ip`, `knx-rs-device` and
`knx-rs-tp` use `knx-rs-core` types in their APIs, and mixing versions ends in type
mismatches. `knx-rs-ip` and `knx-rs-device` call the codec, so their group-value handling
follows the changes below.

### knx-rs-core: encoders are strict

`dpt::encode` returns `DptError::OutOfRange` where 0.13 clamped, masked or padded the value:

- A number outside the range of the field, for example below −128 or above 127 for DPT 6,
  above 65535 for DPT 7, outside the 16-bit range for DPT 8, above 999999 for DPT 15 given
  as a number, a percentage above 100, a scene number above 63 (DPT 17 and 18).
- A `DptValue::Bytes` for a multi-field DPT must have exactly the octets of the DPT. It is
  never shortened or padded.
- DPT 28 rejects a NUL character in the text, because the receiver would cut the text there.

Decoding stays lenient: octets beyond the length of the DPT are ignored, reserved bits are
not read. DPT 16 stays lossy on purpose (cut at 14 characters, `?` for a character the
character set cannot represent), so a long display text still encodes.

### knx-rs-core: other `DptValue` variants and values

| DPT | 0.13 decodes to | 0.14 decodes to |
|-----|-----------------|-----------------|
| 15.000 (access data) | `UInt`, six decimal digits only | `Bytes`, four octets (BCD digits, flags and index). The BCD digits are checked. Encoding still accepts a `UInt` of up to six digits, with all flags and the index 0. |
| 27.001 (32-bit set) | `Int` | `UInt`, a bit set |
| 6.020 (status with mode) | `Int` | `UInt`, a bit field with a one-hot mode. A flag is 1 when set, as in the ETS master data. |
| 251.600 (RGBW) | `UInt`, four octets | `Bytes`, **six octets**: R, G, B, W, a reserved octet and four validity bits. The four-octet form is neither produced nor accepted. |
| 26.001 (scene info) | `UInt`, low six bits only | `UInt`, seven bits, the inactive flag is kept |
| 238.xxx | `UInt`, low six bits only | `UInt`, the whole octet |
| 16.000 (ASCII) | any octet, read as Latin-1 | an octet above `0x7F` is an `OutOfRange` error; 16.001 is unchanged |

DPT 9 follows the standard more closely:

- The encoded value `0x7FFF` means invalid data. It decodes to `Float(NaN)`, and
  `Float(NaN)` encodes to it. 0.13 decoded `0x7FFF` as a number and encoded `NaN` as 0.
- The largest value is 670433.28, the smallest −671088.64. Anything outside is an
  `OutOfRange` error.
- The mantissa is rounded once to the nearest step instead of being truncated while the
  exponent grows, so large values can encode one step differently.

`Dpt::wire_size()` and the other size functions follow: 251 changes from four to six octets.
The groups that 0.13 answered with `DptWireSize::Unknown` have a size now, and DPT 24 and 267
are `VariableBytes` like DPT 28.

### What is new and not breaking

Every main group of KNX Standard `03_07_02` now has a codec (20 to 25, 30, 31, 200 to 284),
plus 275, 285, 287 and 288 from the ETS master data. 0.13 answered these with
`DptError::UnsupportedDpt`. The new module `dpt::typed` names the fields of several
multi-field types; see [DPT Coverage](#dpt-coverage).

Changes for earlier versions are listed in the [changelog](CHANGELOG.md).

## Features

### knx-rs-core

- **Addresses** — `IndividualAddress` (1.1.1), `GroupAddress` (1/0/1), with `Display`, `FromStr`, optional `serde`
- **CEMI frames** — parse and serialize with full read/write access to all control fields
- **TPDU / APDU** — structured PDU types with all ~60 APCI service codes
- **DPT conversions** — every main group of KNX Standard `03_07_02` v02.02.01 (1 to 31 and 200 to 284), checked against the standard; the OpenKNX C++ reference serves as golden vectors for the groups it implements
- **KNXnet/IP types** — frame header, service types, connection header, HPAI
- **`no_std` + `alloc`** — runs on embedded targets (ARM Cortex-M, RISC-V)

### knx-rs-ip

- **Tunnel connection** — connect handshake, 3× retry, heartbeat, auto-reconnect
- **Router connection** — multicast routing with rate limiting (50 pkt/s per
  KNX spec). `recv_event()` also exposes router-reported `RoutingLostMessage`
  diagnostics with source, device state, and lost-routing-frame count;
  `recv()` remains frame-only.
- **Device server** — accept incoming tunnel connections from ETS on port 3671, simultaneous multicast routing and unicast tunneling.
  Frames are delivered to tunnel clients as `L_Data.ind`, a client's `L_Data.req` is confirmed with an `L_Data.con`, a client that
  does not acknowledge a frame is dropped without delaying the other clients (each has its own queue), and the server task never waits for its consumer. `stop()` and `shutdown()` (and
  dropping the server) release the UDP socket. Started with a `DeviceDescription` (`DeviceServer::start_with`), it answers `SEARCH_REQUEST` and
  `DESCRIPTION_REQUEST`, so discovery (ETS "Discover interfaces", `knx_rs_ip::discover`) finds it and a client can
  describe it; without one it stays silent and has to be added by IP address. The extended search
  (`SEARCH_REQUEST_EXTENDED`, which XKNX sends first) is answered as well, honouring the programming mode, MAC address and
  service selectors; IP configuration, tunnelling slots and extended device information blocks are not provided
- **Discovery** — search request/response for finding gateways on the local network
- **Multiplexer** — fan out one connection into multiple independent handles
- **URL parsing** — `udp://`, `tunnel://`, `router://` with multicast auto-detection

### knx-rs-device

- **Property system** — data-backed and callback-backed properties with `const` metadata
- **Interface objects** — device object, application program, with unified indexed access
- **Table objects** — address table, association table, group object table (ETS-loadable)
- **Group objects** — `ComFlag` state machine, DPT-aware values, update callbacks
- **Bus Access Unit (BAU)** — processes CEMI frames, handles all KNX application-layer services including connected-mode transport
- **Memory management** — `MemoryBackend` trait, RAM backend, C++-compatible persistence format
- **`no_std` + `alloc`** — runs on embedded targets

### knx-rs-prod

- **Renumber + validate** — rewrite readable string ids (`_UP-Z01000`, …) to the integer suffixes ETS requires at import, remapping every reference in lock-step, then a structural sanity check (id format, dangling refs, duplicate ids); optional XSD validation. See [Renumbering ids for ETS](#renumbering-ids-for-ets)
- **Hash** — clean-room Rust reimplementation of the ETS `Knx.Ets.XmlSigning.dll` *registration-hash* algorithm, verified byte-exact against 28 test files from 5 manufacturers
- **Fingerprint** — compute the registration-relevant MD5 hash and patch the resulting fingerprint into the application ID
- **Split** — split monolithic XML into Catalog.xml, Hardware.xml, Application.xml with per-category translation filtering
- **Sign** — RSA-sign the `M-XXXX` folder into an `M-XXXX.signature` and embed `knx_master.xml`, using **a signing key you supply** (PEM or .NET `<RSAKeyValue>` XML) — see [Signing](#signing-bring-your-own-ets-key)
- **Package** — assemble the `M-XXXX/` folder and ZIP it into a `.knxprod`

> **Signing needs your own key — none is bundled.** ETS validates each product against an RSA-1024 signature produced by the closed-source `Knx.Ets.XmlSigning.dll`; the key lives inside that DLL and is not public (even OpenKNXproducer/Kaenx-Creator shell out to it). `knx-rs-prod` ships the signing *algorithm*, not a key: you extract the key from your **own licensed ETS** and pass it in. Without `--key`, the output is unsigned (maybe not importable by ETS). See [issue #9](https://github.com/metaneutrons/knx-rs/issues/9).

## Quick Start

### Client: read from a KNX gateway

```rust
use knx_rs_core::dpt::{self, DPT_VALUE_TEMP};
use knx_rs_ip::{KnxConnection, connect, parse_url};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let spec = parse_url("udp://192.168.1.50:3671")?;
    let mut conn = connect(spec).await?;

    while let Some(frame) = conn.recv().await {
        if let Ok(temp) = dpt::decode(DPT_VALUE_TEMP, frame.payload()) {
            println!("{}: {temp:.1}°C", frame.destination_address());
        }
    }
    Ok(())
}
```

### Device: ETS-programmable KNX IP device

```rust
use std::net::Ipv4Addr;
use knx_rs_device::{bau::Bau, device_object, group_object::GroupObject};
use knx_rs_ip::tunnel_server::{DeviceServer, ServerEvent};
use knx_rs_core::dpt::DPT_VALUE_TEMP;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let device = device_object::new_device_object(
        [0x00, 0xFA, 0x01, 0x02, 0x03, 0x04], // serial
        [0x00; 6],                               // hardware type
    );
    let mut bau = Bau::new(device, 10, 2);
    let mut server = DeviceServer::start(Ipv4Addr::UNSPECIFIED).await?;

    loop {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        tokio::select! {
            Some(event) = server.recv() => {
                match event {
                    ServerEvent::TunnelFrame(frame)
                    | ServerEvent::RoutingFrame(frame) => {
                        bau.process_frame(&frame, now);
                        bau.poll(now);
                        while let Some(out) = bau.next_outgoing_frame() {
                            server.send_frame(out).await?;
                        }
                    }
                }
            }
        }
    }
}
```

## Generating .knxprod Files

`knx-rs-prod` implements the `.knxprod` pipeline in pure Rust — generating the product XML, computing the byte-exact ETS **registration hash**, RSA-**signing** the product folder (with a key you supply), and packaging the archive — with no .NET, no Wine, and no Windows VM.

```
Rust source code (GO definitions, parameters)
         ↓  cargo xtask generate-xml
   MyDevice.xml (generated, not hand-written; readable string ids OK)
         ↓  knx-rs-prod --renumber --key signing-key.pem --fetch-master
   MyDevice.knxprod  (integer ids + registration hash + M-XXXX.signature + knx_master.xml)
         ↓
   ETS Import
```

This is the approach used by [SnapDog](https://github.com/metaneutrons/snapdog): a Rust `xtask` reads the group object definitions from the device firmware (SSOT — the same constants that configure the BAU at runtime) and generates the complete ETS product XML with human-readable ids. Then `knx-rs-prod` normalises the ids (`--renumber`, see below), hashes, signs, and packages it. The XML is a build artifact, never hand-edited.

Without `--key`, `knx-rs-prod` still does everything except the RSA signature, producing an unsigned archive (maybe not importable by ETS). Authoring the XML by hand? [OpenKNXproducer](https://github.com/OpenKNX/OpenKNXproducer) remains a fine front end — `knx-rs-prod` replaces only its signing step.

### Signing (bring your own ETS key)

ETS accepts a `.knxprod` only if the `M-XXXX` folder carries a valid RSA-1024 `M-XXXX.signature` and the archive ships a `knx_master.xml`. That signature is produced by the closed-source `Knx.Ets.XmlSigning.dll`, whose signing key is not public — so **`knx-rs-prod` ships the signing algorithm, never a key.** You supply a key extracted from **your own licensed ETS installation** and pass it at runtime.

Install and sign (signing is built in; `fetch` is only for auto-downloading the master):

```sh
cargo install knx-rs-prod --features fetch   # or plain `cargo install knx-rs-prod` + --knx-master

# PEM key + explicit master file
knx-rs-prod MyDevice.xml -o MyDevice.knxprod \
    --key signing-key.pem --knx-master knx_master.xml

# key + auto-downloaded master
knx-rs-prod MyDevice.xml -o MyDevice.knxprod \
    --key signing-key.pem --fetch-master
```

The `--key` file may be **PEM** (PKCS#8 or PKCS#1) or the **.NET `<RSAKeyValue>` XML** that `RSA.ToXmlString(true)` emits — the zero-conversion export from a .NET/ETS context. `knx_master.xml` is the public KNX master-data file for your schema version (`--fetch-master` pulls it from `update.knx.org`, or point `--knx-master` at a local copy). As a library, call `knx_rs_prod::generate_signed_knxprod`.

> **Verified byte-exact.** `knx-rs-prod` reproduces the `M-XXXX.signature` that the ETS `Knx.Ets.XmlSigning.dll` produces, byte-for-byte, validated against a reference `.knxprod`. The algorithm: for each file under the folder, `"<relpath>:Base64(SHA1(bytes))"`, sorted by path and joined with `,`, then RSA-PKCS#1-v1.5/SHA-1 signed. One residual caveat — `InvariantCulture` collation of deeply-nested `Baggages\…` names uses ordinal ordering here (correct for the common flat layout). See [issue #9](https://github.com/metaneutrons/knx-rs/issues/9).

### Renumbering ids for ETS

ETS parses the integer suffix of every id (`_P-`, `_UP-`, `_O-`, `_R-`, `_PB-`, `_PS-`) as a base-10 number **at import time** — a rule the schema does not enforce, so XML with **readable string ids** (e.g. `_UP-Z01000`) validates but then fails import with `'G' is not a legal digit for base 10`. `--renumber` rewrites every `ApplicationProgram`-scoped id suffix to a unique integer and remaps every reference in lock-step, then runs a structural **sanity check** (id format, dangling refs, duplicate ids) — the pure-Rust equivalent of OpenKNXproducer's `Renumber`/`ConvertKoIds`. Add `--xsd <schema.xsd>` to also validate against an ETS `project/NN` schema (via `xmllint`; schema is caller-supplied). As a library: `knx_rs_prod::normalize_ids(&xml)`.

### Writing an xtask for XML generation

Create a `xtask/` crate in your workspace that imports your device's GO definitions and generates the XML:

```rust
// xtask/src/main.rs
use std::path::Path;
use my_device::group_objects::{ZONE_GOS, CLIENT_GOS, MAX_ZONES};

fn main() {
    let xml = generate_product_xml();  // builds KNX XML from GO constants
    std::fs::write("MyDevice.xml", &xml).unwrap();

    // Optionally, run knx-rs-prod directly:
    knx_rs_prod::generate_knxprod(
        Path::new("MyDevice.xml"),
        Path::new("MyDevice.knxprod"),
    ).unwrap();
}
```

The key insight: your GO definitions, parameter memory layout, and DPT mappings are `const` data in your firmware crate. The xtask reads them at build time to generate the XML — no duplication, no drift between firmware and ETS configuration.

### Local usage (CLI)

```sh
# Install from crates.io
cargo install knx-rs-prod

# Or build from source
cargo build --release -p knx-rs-prod

# Generate .knxprod from product XML
knx-rs-prod MyDevice.xml -o MyDevice.knxprod

# Normalise readable ids, validate, and sign
knx-rs-prod MyDevice.xml -o MyDevice.knxprod --renumber --xsd knx_project-20.xsd --key signing-key.pem --fetch-master
```

### As a library

Add `knx-rs-prod` to your `Cargo.toml` (without the `cli` feature) and call `knx_rs_prod::generate_knxprod()` — see the xtask example above.

### CI Integration

Add `.knxprod` generation to your GitHub Actions workflow — runs on Linux, no Windows runner needed:

```yaml
jobs:
  knxprod:
    name: Generate .knxprod
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v6
      - uses: dtolnay/rust-toolchain@stable
      - uses: Swatinem/rust-cache@v2

      # Option A: xtask generates XML + knxprod in one step
      - run: cargo xtask knxprod

      # Option B: knx-rs-prod CLI on existing XML
      # - run: cargo run --release -p knx-rs-prod -- firmware/MyDevice.xml -o MyDevice.knxprod

      - uses: actions/upload-artifact@v4
        with:
          name: knxprod
          path: "*.knxprod"
```

For release workflows, attach the `.knxprod` as a release asset alongside your firmware binary.

### How the hash works

The `Hash` attribute on `<ApplicationProgram>` is computed by a clean-room Rust reimplementation of the closed-source `Knx.Ets.XmlSigning.dll`. The algorithm was reconstructed through analysis of the ETS signing process and verified byte-exact against 28 test files from 5 manufacturers (MDT, Gira, ABB, Siemens, OpenKNX).

Key aspects: forward-only XML reader with recursively sorted children, .NET `InvariantCulture` string comparison, 89 registration-relevant element types, IEEE 754 double serialization for float attributes, parent-conditional ordering for `ParameterRefRef` elements.

Full documentation: [knx-rs-prod/HASHING.md](knx-rs-prod/HASHING.md)

## DPT Coverage

Every main group of the KNX Standard "Datapoint Types" (`03_07_02`, v02.02.01) has a codec:
1 to 31 and 200 to 284 (the standard defines no 208, 226 to 228, 233 and 258 to 264).

| Groups | Value type | Notes |
|--------|------------|-------|
| 1, 2, 3 | `Bool`, `UInt` | 1 to 4 bits |
| 4 | `UInt` | character (4.001 ASCII, 4.002 ISO 8859-1) |
| 5 | `UInt`, `Float` | 5.001 and 5.003 scaled, the rest raw |
| 6, 8, 13 | `Int` | 6.020 (status with mode) is a bit field (a set flag is 1) and decodes to `UInt` |
| 7, 12 | `UInt` | |
| 9, 14 | `Float` | 9: the wire value `0x7FFF` (invalid data) is `NaN` in both directions |
| 15 | `Bytes` | six BCD digits plus the flags and index octet |
| 16, 24, 28 | `Text` | 16: 14 octets, 24: ISO 8859-1 and 28: UTF-8, both NUL-terminated |
| 17, 18, 26 | `UInt` | scene number, scene control, scene info (the inactive flag is kept) |
| 20, 21, 22, 23, 25, 27, 30, 31, 236, 238 | `UInt` | enumerations and bit sets of 1 to 32 bits |
| 29 | `Int64` | |
| 232 | `UInt` | RGB as `0x00RRGGBB` |
| 10, 11, 19, 200 to 224, 225 to 257, 265 to 284 | `Bytes` | multi-field groups as the exact octets of the format (251 RGBW is six octets, with its validity bits) |

Multi-field groups are carried unchanged because the standard defines no receiver behaviour for
reserved bits or out-of-range fields. Encoding is strict (a value that does not fit is an error,
never clamped or padded); decoding is lenient. Not covered by a typed value: the field-level
structure of the `Bytes` groups.

Beyond the standard, 275 (four F16), 285 (IPv6 address), 287 (RGB and temperature transition) and 288 (brightness and colour with
transition) are carried as in the ETS 6.3 master data. The sizes of all groups are checked against
`knx_master.xml` by `knx-rs-core/tests/master_data.rs`; the file is not in the repository, set
`KNX_MASTER_XML` to a copy to run it (the test skips without it).

Where the standard is ambiguous or contradicts itself (for example the axis order in 243.600, the
validity polarity), the octets are carried as they are and nothing is
interpreted; the sources of the open points are listed in `knx-rs-core/src/dpt/convert/compound.rs`.

For the multi-field types whose layout is settled, `knx_rs_core::dpt::typed` names the fields on
top of those octets: date (11.001), date and time (19.001), the status types 207.100, 207.105 and
207.600, metering value (229.001), active energy with tariff (235.001) and RGBW (251.600). The bit
positions of the flags are checked against the master data by the same test.

## Testing

Validated against the [OpenKNX/knx](https://github.com/OpenKNX/knx) C++ reference stack:

- **Golden test vectors** — C++ harness (`test-vectors/generate.cpp`) generates JSON fixtures for CEMI frames, CEMI setters, and DPT conversions, verified byte-for-byte in Rust
- **Integration tests** — tunnel server ↔ client on real UDP loopback (connect, heartbeat, frame exchange, disconnect), plus the device server's acknowledgement, confirmation, backpressure, fairness and lifecycle behaviour
- **Interoperability with knxd** — the tunnel client and the device server are tested against a real [knxd](https://github.com/knxd/knxd) in Docker, in their own CI job
- **Unit tests** — extensive coverage across all crates: protocol types, DPT conversions, parsers, the load state machine, and the BAU service handlers
- **knxprod hash verification** — 28 test files from 5 manufacturers, byte-exact match with ETS DLL output

```sh
# Run all tests
cargo test -- --test-threads=1

# Run with all features
cargo test -p knx-rs-core --all-features

# Verify no_std
cargo check -p knx-rs-core --no-default-features --target thumbv7em-none-eabihf

# knxprod hash tests
cargo test -p knx-rs-prod
```

## Architecture

```
Application code ←→ GroupObjects ←→ BAU ←→ DeviceServer (port 3671)
                                     ↕           ↕            ↕
                              InterfaceObjects  Multicast    Tunnel
                                     ↕         (routing)   (ETS)
                                DeviceMemory

Rust xtask / OpenKNXproducer ──→ Product XML ──→ knx-rs-prod ──→ .knxprod ──→ ETS
```

## Development

```sh
# Build everything
cargo build --workspace

# Run all tests (integration tests need single-threaded)
cargo test -- --test-threads=1

# Clippy (pedantic + nursery)
cargo clippy --workspace

# Format
cargo fmt --all

# Generate docs
cargo doc --no-deps --open

# Check no_std targets
cargo check -p knx-rs-core --no-default-features --target thumbv7em-none-eabihf
cargo check -p knx-rs-device --no-default-features --target thumbv7em-none-eabihf
```

## Acknowledgements

This project builds on the work of the [OpenKNX](https://github.com/OpenKNX) community and the original [thelsing/knx](https://github.com/thelsing/knx) C++ stack by Thomas Kunze. The DPT conversion logic, CEMI frame layout, and protocol constants are derived from the [OpenKNX/knx](https://github.com/OpenKNX/knx) fork (v2.3.1), which is maintained by the OpenKNX team.

The `.knxprod` hashing algorithm was reconstructed through analysis of the `Knx.Ets.XmlSigning.dll` from the ETS distribution. No ETS source code was used — the implementation is a clean-room reimplementation verified against the DLL's output.

We are grateful for the OpenKNX community's work in creating and maintaining an open-source KNX device stack that made this Rust reimplementation possible.

## License

knx-rs is distributed under [GPL-3.0-only](LICENSE). New contributions are
licensed under Apache-2.0 through the [Contributor License Agreement](CONTRIBUTION-LICENSE.md).
This allows those contributions to be used in future releases under other terms,
including licences without copyleft. Third-party material remains subject to its
own licence.
