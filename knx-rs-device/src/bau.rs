// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Fabian Schmieder

//! Bus Access Unit (BAU) — the main KNX device controller.
//!
//! Ties together all device components and processes incoming CEMI frames.

use alloc::collections::VecDeque;
use alloc::vec;
use alloc::vec::Vec;

use knx_rs_core::address::{DestinationAddress, GroupAddress, IndividualAddress};
use knx_rs_core::cemi::CemiFrame;
use knx_rs_core::dpt::Dpt;
use knx_rs_core::message::MessageCode;
use knx_rs_core::tpdu::Tpdu;
use knx_rs_core::types::{AddressType, Confirm, Priority};

use crate::address_table::AddressTable;
use crate::application_layer::{self, AppIndication};
use crate::association_table::AssociationTable;
use crate::device_object;
use crate::group_object::{ComFlag, GroupObjectStore};
use crate::group_object_table::{GroupObjectDescriptor, GroupObjectTable};
use crate::interface_object::InterfaceObject;
use crate::property::{AccessLevel, DataProperty, Property, PropertyDataType, PropertyId};
use crate::table_object::{MAX_MEMORY_SIZE, TableObject};
use crate::transport_layer::TransportLayer;

/// Mask version for IP devices (System B).
pub const MASK_VERSION_IP: u16 = knx_rs_core::knxip::DeviceProfile::IP.mask;

// ── Standard interface object indices (KNX spec) ─────────────
//
// Derived from the ObjectType discriminants so the index↔object mapping has a
// single source of truth (the constructor builds objects in this order).

// Physical interface-object INDICES for the System B object layout
// (0=Device, 1=AddrTable, 2=AssocTable, 3=GroupObjTable/OT9, 4=AppProgram). ETS
// addresses interface objects by position, so these are the vec/`table_object`
// indices — NOT ObjectType discriminants. They coincide for addr/assoc (index ==
// OT), but the OT9 group-object table sits at index 3 ahead of the application
// program (OT3), pushing the app program to index 4 where ETS/`.knxprod` address it.

/// Object index for the address table object.
const OBJ_ADDR_TABLE: u8 = 1;
/// Object index for the association table object.
const OBJ_ASSOC_TABLE: u8 = 2;
/// Object index for the group object table object (`ObjectType` 9).
const OBJ_GROUP_OBJ_TABLE: u8 = 3;
/// Object index for the application program object. Index 4 (NOT the OT3
/// discriminant): ETS and the `.knxprod` `LdCtrl*` ops address it as `ObjIdx="4"`.
pub(crate) const OBJ_APP_PROGRAM: u8 = 4;
pub(crate) const OBJ_AP2: u8 = 5;

// ── KNX restart erase codes (KNX 3/5/2) ─────────────────────

// KNX master-reset erase codes (KNX 3/5/2, EraseCode enum). Non-contiguous —
// FactoryReset is 0x02, not the top of a 1..4 range.
/// Confirmed restart: restart only, no data reset.
const ERASE_CONFIRMED_RESTART: u8 = 0x01;
/// Factory reset: full reset including the individual address.
const ERASE_FACTORY_RESET: u8 = 0x02;
/// Reset the individual address to the unprogrammed default.
const ERASE_RESET_IA: u8 = 0x03;
/// Reset the application program.
const ERASE_RESET_AP: u8 = 0x04;
/// Reset parameters.
const ERASE_RESET_PARAM: u8 = 0x05;
/// Reset group links (address + association tables).
const ERASE_RESET_LINKS: u8 = 0x06;
/// Factory reset keeping the individual address.
const ERASE_FACTORY_RESET_WITHOUT_IA: u8 = 0x07;
/// Unprogrammed default individual address (15.15.255).
const DEFAULT_INDIVIDUAL_ADDRESS: u16 = 0xFFFF;

// ── KNX system network parameter constants ───────────────────

/// Property ID for serial number (KNX system network parameter read).
const PID_SERIAL_NUMBER: u16 = 11;
/// `A_SystemNetworkParameter_Read` operand `NM_Read_SerialNumber_By_ProgrammingMode`
/// (KNX 3/5/2): read the serial number of devices currently in programming mode.
const NM_READ_SERIAL_BY_PROG_MODE: u8 = 0x01;
/// Object type for the device object.
const OBJECT_TYPE_DEVICE: u16 = 0;
/// Domain address for IP devices (always 0).
const DOMAIN_ADDRESS_IP: u16 = 0;
/// Restart response: no error.
const RESTART_ERROR_CODE_OK: u8 = 0;
/// Restart response: unsupported erase code (KNX ref `invalidEraseCode`).
const RESTART_ERROR_CODE_UNSUPPORTED: u8 = 0x02;
/// Restart response: zero process time (used on error).
const RESTART_PROCESS_TIME_ZERO: u16 = 0;
/// Restart response: default process time in seconds (KNX ref `kRestartProcessTime`).
const RESTART_PROCESS_TIME_DEFAULT: u16 = 3;
/// Default ADC value (no ADC hardware).
const ADC_VALUE_DEFAULT: u16 = 0;
/// Authorization level: full access (no restrictions).
const AUTH_LEVEL_FULL: u8 = 0;
/// Memory extended read/write return code: success (KNX `ReturnCodes::Success`).
const MEM_EXT_RETURN_OK: u8 = 0x00;
/// Memory extended read/write return code: address out of range (KNX
/// `ReturnCodes::AddressVoid`). NB 0x01 is `SuccessWithCrc`, not an error.
const MEM_EXT_RETURN_ERROR: u8 = 0xFD;
/// KNX `ReturnCodes::Success` — service executed successfully.
const RETURN_CODE_SUCCESS: u8 = 0x00;
/// KNX `ReturnCodes::AccessReadOnly` — write access to a read-only resource.
const RETURN_CODE_ACCESS_READ_ONLY: u8 = 0xFB;
/// KNX `ReturnCodes::AddressVoid` — the addressed resource/property is not present.
const RETURN_CODE_ADDRESS_VOID: u8 = 0xFD;
/// KNX `ReturnCodes::GenericError` — the service/command failed.
const RETURN_CODE_WRITE_FAILED: u8 = 0xFF;
/// Broadcast group address (raw value 0).
const BROADCAST_GA: u16 = 0;

/// Parameters for extended property value services (read/write).
struct ExtPropertyParams {
    object_type: u16,
    object_instance: u16,
    property_id: u16,
    count: u8,
    start_index: u16,
}

/// The Bus Access Unit — main device controller.
pub struct Bau {
    /// Interface objects indexed by object index (0=device, 1=address table, etc.).
    objects: Vec<InterfaceObject>,
    /// Address table.
    pub(crate) address_table: AddressTable,
    /// Association table.
    pub(crate) association_table: AssociationTable,
    /// Address table object (Load State Machine for ETS programming).
    pub(crate) addr_table_object: TableObject,
    /// Association table object (Load State Machine for ETS programming).
    pub(crate) assoc_table_object: TableObject,
    /// Application program table object (Load State Machine for ETS programming).
    pub(crate) app_program_object: TableObject,
    pub(crate) ap2: Option<TableObject>,
    /// Group object table object (OT9 Load State Machine). For a compiled-in
    /// (logical-only) group-object table this stays `Loaded`; it exists so ETS
    /// sees an OT9 object at index 3, keeping the app program at index 4.
    pub(crate) group_object_table_object: TableObject,
    /// Group object table (logical descriptor data, compiled into firmware).
    pub(crate) group_object_table: GroupObjectTable,
    /// Group objects.
    pub(crate) group_objects: GroupObjectStore,
    /// Transport layer.
    transport: TransportLayer,
    /// Memory area for MemoryRead/Write (table data loaded by ETS).
    memory_area: Vec<u8>,
    /// Outgoing frame queue.
    outbox: VecDeque<CemiFrame>,
    /// Set when an `A_Restart` requests a device restart; the host consumes it via
    /// [`take_restart_pending`](Self::take_restart_pending) to persist and re-init.
    restart_pending: bool,
    /// The last time handed to [`process_frame`](Self::process_frame) or
    /// [`poll`](Self::poll), for the transport layer's timers.
    now_ms: u64,
    /// The peer of the transport connection whose request is being served. Its
    /// answers go out on the connection, as numbered data (the C++ reference:
    /// `ApplicationLayer::individualSend` sends through `dataConnectedRequest`
    /// when the destination is the connected address).
    answering_connection: Option<IndividualAddress>,
}

/// The destination address type a connectionless application service must be
/// carried on to be acted upon (mirrors the C++ `dataGroupIndication` /
/// `dataBroadcastIndication` / `dataIndividualIndication` split).
#[derive(PartialEq, Eq)]
enum AddrScope {
    /// A non-broadcast group address.
    Group,
    /// The broadcast address (group address 0).
    Broadcast,
    /// This device's own individual address.
    Individual,
}

/// The address scope a connectionless `indication`'s service must be received on.
const fn required_scope(indication: &AppIndication) -> AddrScope {
    match indication {
        AppIndication::GroupValueWrite { .. }
        | AppIndication::GroupValueRead { .. }
        | AppIndication::GroupValueResponse { .. } => AddrScope::Group,
        AppIndication::IndividualAddressWrite { .. }
        | AppIndication::IndividualAddressRead
        | AppIndication::IndividualAddressSerialNumberRead { .. }
        | AppIndication::IndividualAddressSerialNumberWrite { .. }
        | AppIndication::SystemNetworkParameterRead { .. } => AddrScope::Broadcast,
        // Management, memory, property, descriptor, restart and authorize/key are
        // point-to-point services addressed to this device's individual address.
        _ => AddrScope::Individual,
    }
}

impl Bau {
    /// Create a new BAU.
    ///
    /// `device` is the device object (index 0). Additional interface objects
    /// can be added with `add_object()`.
    pub fn new(device: InterfaceObject, group_object_count: u16, default_go_size: usize) -> Self {
        Self::build(device, group_object_count, default_go_size, None)
    }

    /// Create a System B device with independent application programs at
    /// indices 4 and 5. Both must load before group communication starts.
    /// Restore only snapshots from the same object layout.
    pub fn new_dual_program(
        device: InterfaceObject,
        group_object_count: u16,
        default_go_size: usize,
    ) -> Self {
        Self::build(
            device,
            group_object_count,
            default_go_size,
            Some(TableObject::new()),
        )
    }

    fn build(
        device: InterfaceObject,
        group_object_count: u16,
        default_go_size: usize,
        ap2: Option<TableObject>,
    ) -> Self {
        use crate::application_program::new_application_program_object;
        use crate::group_object_table::new_group_object_table_object;
        use crate::interface_object::ObjectType;

        // System B object layout: 0=Device, 1=AddrTable, 2=AssocTable,
        // 3=GroupObjTable (OT9), 4=AppProgram. The OT9 object at index 3 keeps
        // the application program at index 4, where ETS/`.knxprod` address it.
        let addr_table_obj = InterfaceObject::new(ObjectType::AddressTable);
        let assoc_table_obj = InterfaceObject::new(ObjectType::AssociationTable);
        let group_obj_table_obj = new_group_object_table_object();
        let app_program_obj = new_application_program_object();

        let mut bau = Self {
            objects: vec![
                device,
                addr_table_obj,
                assoc_table_obj,
                group_obj_table_obj,
                app_program_obj,
            ],
            address_table: AddressTable::new(),
            association_table: AssociationTable::new(),
            addr_table_object: TableObject::new(),
            assoc_table_object: TableObject::new(),
            app_program_object: TableObject::new(),
            ap2,
            // Logical-only group-object table: compiled into firmware, never
            // downloaded, so its load-state machine reports Loaded from the start.
            group_object_table_object: TableObject::new_loaded(),
            group_object_table: GroupObjectTable::new(),
            group_objects: GroupObjectStore::new(group_object_count, default_go_size),
            transport: TransportLayer::new(),
            memory_area: Vec::new(),
            outbox: VecDeque::new(),
            restart_pending: false,
            now_ms: 0,
            answering_connection: None,
        };
        if bau.ap2.is_some() {
            bau.objects.push(new_application_program_object());
        }
        bau.install_io_list();
        bau
    }

    /// Whether an `A_Restart` has requested a device restart since the last
    /// [`take_restart_pending`](Self::take_restart_pending). Read-only peek.
    pub const fn restart_requested(&self) -> bool {
        self.restart_pending
    }

    /// Consume the pending-restart flag: returns `true` if an `A_Restart` was
    /// received since the last call, and clears it. The host should persist any
    /// downloaded state and re-initialize its `KNX` stack when this returns `true`.
    pub const fn take_restart_pending(&mut self) -> bool {
        let pending = self.restart_pending;
        self.restart_pending = false;
        pending
    }

    /// Populate the device object's `PID_IO_LIST` (property 71) from the current
    /// interface-object layout, so ETS can enumerate the device's objects.
    ///
    /// Element `i` is object `i`'s `ObjectType` as a big-endian `u16`, in index
    /// order — e.g. `[Device(0), AddrTable(1), AssocTable(2), GroupObjTable(9),
    /// AppProgram(3)]`. `max_elements` is set to the element count so the
    /// `startIndex == 0` element-count read (which `handle_property_read` derives
    /// from `max_elements`) matches the number of readable elements.
    ///
    /// Called once at construction. Objects appended later via [`add_object`] are
    /// not reflected (the standard System B object set is fixed at construction).
    ///
    /// [`add_object`]: Self::add_object
    fn install_io_list(&mut self) {
        let bytes: Vec<u8> = self
            .objects
            .iter()
            .flat_map(|o| (o.object_type() as u16).to_be_bytes())
            .collect();
        let count = u16::try_from(self.objects.len()).unwrap_or(u16::MAX);
        if let Some(device) = self.objects.first_mut() {
            device.add_property(
                DataProperty::new(
                    PropertyId::IoList,
                    false,
                    PropertyDataType::UnsignedInt,
                    count,
                    AccessLevel::None,
                    &bytes,
                )
                .into(),
            );
        }
    }

    /// The device object (index 0).
    ///
    /// # Panics
    ///
    /// Panics if the object list is empty (violates constructor invariant).
    #[expect(clippy::expect_used, reason = "constructor guarantees index 0 exists")]
    pub fn device(&self) -> &InterfaceObject {
        self.objects
            .first()
            .expect("BAU invariant: device object at index 0")
    }

    /// Mutable device object.
    ///
    /// # Panics
    ///
    /// Panics if the object list is empty (violates constructor invariant).
    #[expect(clippy::expect_used, reason = "constructor guarantees index 0 exists")]
    pub fn device_mut(&mut self) -> &mut InterfaceObject {
        self.objects
            .first_mut()
            .expect("BAU invariant: device object at index 0")
    }

    /// The group object store.
    pub const fn group_objects(&self) -> &GroupObjectStore {
        &self.group_objects
    }

    /// Mutable group object store.
    pub const fn group_objects_mut(&mut self) -> &mut GroupObjectStore {
        &mut self.group_objects
    }

    /// The address table object.
    pub const fn addr_table_object(&self) -> &TableObject {
        &self.addr_table_object
    }

    /// The association table object.
    pub const fn assoc_table_object(&self) -> &TableObject {
        &self.assoc_table_object
    }

    /// The address table (read-only).
    pub const fn address_table(&self) -> &AddressTable {
        &self.address_table
    }

    /// The address table (mutable, for loading from config).
    pub const fn address_table_mut(&mut self) -> &mut AddressTable {
        &mut self.address_table
    }

    /// The association table (read-only).
    pub const fn association_table(&self) -> &AssociationTable {
        &self.association_table
    }

    /// The association table (mutable, for loading from config).
    pub const fn association_table_mut(&mut self) -> &mut AssociationTable {
        &mut self.association_table
    }

    /// Add an interface object. Returns its index, or `None` if full.
    pub fn add_object(&mut self, obj: InterfaceObject) -> Option<u8> {
        let idx = u8::try_from(self.objects.len()).ok()?;
        self.objects.push(obj);
        Some(idx)
    }

    /// Get an interface object by index.
    pub fn object(&self, index: u8) -> Option<&InterfaceObject> {
        self.objects.get(index as usize)
    }

    /// Get a mutable interface object by index.
    pub fn object_mut(&mut self, index: u8) -> Option<&mut InterfaceObject> {
        self.objects.get_mut(index as usize)
    }

    /// Look up the `TableObject` for a given interface object index.
    ///
    /// Returns `None` for object index 0 (device object) which has no table.
    pub const fn table_object(&self, object_index: u8) -> Option<&TableObject> {
        match object_index {
            OBJ_ADDR_TABLE => Some(&self.addr_table_object),
            OBJ_ASSOC_TABLE => Some(&self.assoc_table_object),
            OBJ_GROUP_OBJ_TABLE => Some(&self.group_object_table_object),
            // Exactly the application-program object; user objects added at
            // higher indices have no shared table.
            OBJ_APP_PROGRAM => Some(&self.app_program_object),
            OBJ_AP2 => self.ap2.as_ref(),
            _ => None,
        }
    }

    /// Mutable version of [`table_object`](Self::table_object).
    const fn table_object_mut(&mut self, object_index: u8) -> Option<&mut TableObject> {
        match object_index {
            OBJ_ADDR_TABLE => Some(&mut self.addr_table_object),
            OBJ_ASSOC_TABLE => Some(&mut self.assoc_table_object),
            OBJ_GROUP_OBJ_TABLE => Some(&mut self.group_object_table_object),
            OBJ_APP_PROGRAM => Some(&mut self.app_program_object),
            OBJ_AP2 => self.ap2.as_mut(),
            _ => None,
        }
    }

    /// The device's individual address.
    pub fn individual_address(&self) -> IndividualAddress {
        device_object::individual_address(self.device())
    }

    /// Process an incoming CEMI frame.
    ///
    /// `now_ms` is the current monotonic time in milliseconds, used for
    /// transport layer timeouts and retry logic.
    pub fn process_frame(&mut self, frame: &CemiFrame, now_ms: u64) {
        self.now_ms = now_ms;
        // An L_Data.con is the local confirmation of a frame WE sent, not an
        // incoming service. Route it to the transmit-confirmation path and never
        // fall through to indication dispatch — otherwise the device would parse
        // its own echoed group write as a fresh incoming write.
        if frame.message_code_raw() == MessageCode::LDataCon as u8 {
            self.handle_transmit_confirmation(frame);
            return;
        }

        let Some(tpdu) = frame.tpdu() else { return };

        match &tpdu {
            Tpdu::Control { tpdu_type, .. } => {
                self.process_control_tpdu(frame, *tpdu_type, now_ms);
            }
            Tpdu::Data {
                tpdu_type,
                sequence_number,
                apdu,
            } => {
                self.process_data_tpdu(frame, *tpdu_type, *sequence_number, apdu, now_ms);
            }
        }

        // Process transport layer actions (ACK/NACK/Disconnect frames + connected data)
        self.drain_transport_actions();
    }

    fn process_control_tpdu(
        &mut self,
        frame: &CemiFrame,
        tpdu_type: knx_rs_core::message::TpduType,
        now_ms: u64,
    ) {
        use knx_rs_core::message::TpduType;
        let seq_no = frame.tpdu().map_or(0, |t| match t {
            Tpdu::Control {
                sequence_number, ..
            } => sequence_number,
            Tpdu::Data { .. } => 0,
        });
        match tpdu_type {
            TpduType::Connect => {
                self.transport
                    .connect_indication(frame.source_address(), now_ms);
            }
            TpduType::Disconnect => {
                self.transport.disconnect_indication(frame.source_address());
            }
            TpduType::Ack => {
                self.transport
                    .ack_indication(frame.source_address(), seq_no, now_ms);
            }
            TpduType::Nack => {
                self.transport
                    .nack_indication(frame.source_address(), seq_no, now_ms);
            }
            _ => {}
        }
    }

    fn process_data_tpdu(
        &mut self,
        frame: &CemiFrame,
        tpdu_type: knx_rs_core::message::TpduType,
        sequence_number: u8,
        apdu: &knx_rs_core::apdu::Apdu,
        now_ms: u64,
    ) {
        use knx_rs_core::message::TpduType;
        let source = frame.source_address();

        if tpdu_type == TpduType::DataConnected {
            // Route through transport layer — it handles ACK/NACK and sequence validation.
            let apdu_data = application_layer::encode_raw_apdu(apdu);
            self.transport.data_connected_indication(
                source,
                sequence_number,
                frame.priority(),
                apdu_data,
                now_ms,
            );
        } else {
            // Connectionless: DataGroup, DataBroadcast, DataIndividual. Gate by
            // address type (mirrors the C++ data{Group,Broadcast,Individual}
            // Indication split): group services only on a group address, broadcast
            // services only on the broadcast address, and management/memory/
            // property services only when the frame is addressed to THIS device's
            // individual address — never to another device's, or as a broadcast.
            let Ok(indication) = application_layer::parse_indication(apdu.apdu_type, &apdu.data)
            else {
                return;
            };
            if !self.indication_in_scope(frame, &indication) {
                return;
            }
            self.dispatch_indication(frame, source, indication);
        }
    }

    /// Whether a connectionless `indication` arrived on the destination address
    /// type its service requires (see [`required_scope`]).
    fn indication_in_scope(&self, frame: &CemiFrame, indication: &AppIndication) -> bool {
        let is_group = frame.address_type() == AddressType::Group;
        let dst = frame.destination_address_raw();
        match required_scope(indication) {
            AddrScope::Group => is_group && dst != 0,
            AddrScope::Broadcast => is_group && dst == 0,
            AddrScope::Individual => !is_group && dst == self.individual_address().raw(),
        }
    }

    fn dispatch_indication(
        &mut self,
        frame: &CemiFrame,
        source: IndividualAddress,
        indication: AppIndication,
    ) {
        match &indication {
            AppIndication::GroupValueWrite { .. }
            | AppIndication::GroupValueResponse { .. }
            | AppIndication::GroupValueRead { .. } => {
                self.dispatch_group_services(frame, source, indication);
            }
            AppIndication::DeviceDescriptorRead { .. }
            | AppIndication::Restart
            | AppIndication::RestartMasterReset { .. }
            | AppIndication::IndividualAddressWrite { .. }
            | AppIndication::IndividualAddressRead
            | AppIndication::AuthorizeRequest { .. }
            | AppIndication::KeyWrite { .. } => {
                self.dispatch_device_management(source, &indication);
            }
            AppIndication::PropertyValueRead { .. }
            | AppIndication::PropertyValueWrite { .. }
            | AppIndication::PropertyDescriptionRead { .. } => {
                self.dispatch_property_services(source, indication);
            }
            AppIndication::MemoryRead { .. }
            | AppIndication::MemoryWrite { .. }
            | AppIndication::MemoryExtRead { .. }
            | AppIndication::MemoryExtWrite { .. } => {
                self.dispatch_memory_services(source, indication);
            }
            AppIndication::PropertyValueExtRead { .. }
            | AppIndication::PropertyValueExtWriteCon { .. }
            | AppIndication::PropertyValueExtWriteUnCon { .. }
            | AppIndication::FunctionPropertyCommand { .. }
            | AppIndication::FunctionPropertyState { .. }
            | AppIndication::SystemNetworkParameterRead { .. }
            | AppIndication::AdcRead { .. }
            | AppIndication::IndividualAddressSerialNumberRead { .. }
            | AppIndication::IndividualAddressSerialNumberWrite { .. } => {
                self.dispatch_ext_property_services(source, indication);
            }
            AppIndication::PropertyExtDescriptionRead {
                object_type,
                object_instance,
                property_id,
                description_type,
                property_index,
            } => {
                self.handle_property_ext_description_read(
                    source,
                    *object_type,
                    *object_instance,
                    *property_id,
                    *description_type,
                    *property_index,
                );
            }
        }
    }

    fn dispatch_group_services(
        &mut self,
        frame: &CemiFrame,
        _source: IndividualAddress,
        indication: AppIndication,
    ) {
        match indication {
            AppIndication::GroupValueWrite { data, .. } => {
                self.handle_group_value_write(frame, &data);
            }
            AppIndication::GroupValueResponse { data, .. } => {
                self.handle_group_value_response(frame, &data);
            }
            AppIndication::GroupValueRead { .. } => {
                self.handle_group_value_read(frame);
            }
            _ => {}
        }
    }

    fn dispatch_device_management(
        &mut self,
        source: IndividualAddress,
        indication: &AppIndication,
    ) {
        match *indication {
            AppIndication::DeviceDescriptorRead { descriptor_type: 0 } => {
                self.queue_device_descriptor_response(source);
            }
            AppIndication::DeviceDescriptorRead { .. } => {
                self.queue_device_descriptor_unsupported(source);
            }
            AppIndication::RestartMasterReset {
                erase_code,
                channel: _,
            } => {
                self.handle_restart_master_reset(source, erase_code);
            }
            AppIndication::IndividualAddressWrite { address }
                if device_object::prog_mode(self.device()) =>
            {
                device_object::set_individual_address(self.device_mut(), address);
            }
            AppIndication::IndividualAddressRead if device_object::prog_mode(self.device()) => {
                self.queue_individual_address_response();
            }
            AppIndication::AuthorizeRequest { key: _ } => {
                self.queue_authorize_response(source, AUTH_LEVEL_FULL);
            }
            AppIndication::KeyWrite { level, key: _ } => {
                self.queue_key_response(source, level);
            }
            AppIndication::Restart => {
                self.handle_basic_restart();
            }
            _ => {}
        }
    }

    /// Handle a plain `A_Restart` (`BasicRestart`, APCI 0x380).
    ///
    /// Emits NO response (only a master reset returns a `RestartMasterResetResponse`).
    /// Actively drops the open connection so the programming tool sees it go away
    /// — the observable analogue of the reboot in the C++ reference, where the
    /// restart tears down the `T_Connect` ETS opened — and flags a restart for the
    /// host to act on (persist downloaded state, re-initialize). A malformed
    /// `A_Restart` with reserved bits set never reaches here: the exact APCI match
    /// (0x380) rejects it during decode.
    fn handle_basic_restart(&mut self) {
        self.transport.disconnect_request();
        self.restart_pending = true;
    }

    fn dispatch_property_services(&mut self, source: IndividualAddress, indication: AppIndication) {
        match indication {
            AppIndication::PropertyValueRead {
                object_index,
                property_id,
                count,
                start_index,
            } => {
                self.handle_property_read(source, object_index, property_id, count, start_index);
            }
            AppIndication::PropertyValueWrite {
                object_index,
                property_id,
                count,
                start_index,
                data,
            } => {
                self.handle_property_write(
                    source,
                    object_index,
                    property_id,
                    count,
                    start_index,
                    &data,
                );
            }
            AppIndication::PropertyDescriptionRead {
                object_index,
                property_id,
                property_index,
            } => {
                self.handle_property_description_read(
                    source,
                    object_index,
                    property_id,
                    property_index,
                );
            }
            _ => {}
        }
    }

    fn dispatch_memory_services(&mut self, source: IndividualAddress, indication: AppIndication) {
        match indication {
            AppIndication::MemoryRead { count, address } => {
                self.handle_memory_read(source, count, address);
            }
            AppIndication::MemoryWrite {
                count: _,
                address,
                data,
            } => {
                self.handle_memory_write(address, &data);
            }
            AppIndication::MemoryExtRead { count, address } => {
                self.handle_memory_ext_read(source, count, address);
            }
            AppIndication::MemoryExtWrite {
                count: _,
                address,
                data,
            } => {
                self.handle_memory_ext_write(source, address, &data);
            }
            _ => {}
        }
    }

    fn dispatch_ext_property_services(
        &mut self,
        source: IndividualAddress,
        indication: AppIndication,
    ) {
        match indication {
            AppIndication::PropertyValueExtRead {
                object_type,
                object_instance,
                property_id,
                count,
                start_index,
            } => {
                self.handle_property_value_ext_read(
                    source,
                    object_type,
                    object_instance,
                    property_id,
                    count,
                    start_index,
                );
            }
            AppIndication::PropertyValueExtWriteCon {
                object_type,
                object_instance,
                property_id,
                count,
                start_index,
                data,
            } => {
                let params = ExtPropertyParams {
                    object_type,
                    object_instance,
                    property_id,
                    count,
                    start_index,
                };
                self.handle_property_value_ext_write(source, &params, &data, true);
            }
            AppIndication::PropertyValueExtWriteUnCon {
                object_type,
                object_instance,
                property_id,
                count,
                start_index,
                data,
            } => {
                let params = ExtPropertyParams {
                    object_type,
                    object_instance,
                    property_id,
                    count,
                    start_index,
                };
                self.handle_property_value_ext_write(source, &params, &data, false);
            }
            AppIndication::FunctionPropertyCommand {
                object_index,
                property_id,
                data: _,
            } => {
                // No interface-object function-property handler is implemented
                // yet: the command is acknowledged with an empty state response
                // and its data is intentionally not acted upon. Kept separate
                // from FunctionPropertyState so a real command handler can be
                // added here without touching the state-read path.
                self.queue_function_property_state_response(source, object_index, property_id, &[]);
            }
            AppIndication::FunctionPropertyState {
                object_index,
                property_id,
                data: _,
            } => {
                self.queue_function_property_state_response(source, object_index, property_id, &[]);
            }
            AppIndication::SystemNetworkParameterRead {
                object_type,
                property_id,
                test_info,
            } => {
                self.handle_system_network_parameter_read(object_type, property_id, &test_info);
            }
            AppIndication::AdcRead { channel, count } => {
                self.queue_adc_response(source, channel, count);
            }
            AppIndication::IndividualAddressSerialNumberRead { serial } => {
                self.handle_individual_address_serial_number_read(serial);
            }
            AppIndication::IndividualAddressSerialNumberWrite { serial, address } => {
                self.handle_individual_address_serial_number_write(serial, address);
            }
            _ => {}
        }
    }

    /// Poll for outgoing frames. Drives pending group object writes/reads.
    ///
    /// `now_ms` is the current monotonic time in milliseconds.
    pub fn poll(&mut self, now_ms: u64) {
        self.now_ms = now_ms;
        // Transport layer timeouts and buffered request retry
        self.transport.poll(now_ms);
        self.drain_transport_actions();

        // Don't send group telegrams until tables are loaded
        if !self.configured() {
            return;
        }

        while let Some(asap) = self.group_objects.next_pending() {
            let Some(go) = self.group_objects.get(asap) else {
                break;
            };
            // Snapshot the request; the immutable borrow ends with this clone.
            let write_data = match go.comm_flag() {
                ComFlag::WriteRequest => Some((go.dpt(), go.value_ref().to_vec())),
                ComFlag::ReadRequest => None,
                _ => break,
            };

            // The flag MUST always advance out of the pending state, otherwise
            // next_pending() reselects the same ASAP and poll() spins forever.
            // An unmapped ASAP transitions to Error rather than hanging.
            let new_flag = self
                .resolve_group_address(asap)
                .map_or(ComFlag::Error, |ga| {
                    match &write_data {
                        Some((dpt, data)) => {
                            if !self.queue_group_value_write(ga, *dpt, data) {
                                return ComFlag::Error;
                            }
                        }
                        None => self.queue_group_value_read(ga),
                    }
                    ComFlag::Transmitting
                });

            if let Some(go) = self.group_objects.get_mut(asap) {
                go.set_comm_flag(new_flag);
            }
        }
    }

    /// Resolve the destination group address a group object (`asap`) sends to,
    /// via the association table (ASAP → TSAP) and address table (TSAP → GA).
    fn resolve_group_address(&self, asap: u16) -> Option<u16> {
        self.association_table
            .translate_asap(asap)
            .and_then(|tsap| self.address_table.get_group_address(tsap))
    }

    /// Handle an `L_Data.con` (local transmit confirmation) for a frame the device
    /// sent. For a group-addressed confirmation, advance the group object that is
    /// transmitting to that group address out of `Transmitting` — to `Ok` on a
    /// positive confirmation, `Error` on a negative one (cEMI ctrl1 bit 0). This
    /// is what lets the application observe that a sent value went out (or failed)
    /// instead of leaving the object stuck in `Transmitting`.
    fn handle_transmit_confirmation(&mut self, frame: &CemiFrame) {
        if frame.address_type() != AddressType::Group {
            return; // Only group sends carry group-object transmit state.
        }
        let ga = frame.destination_address_raw();
        let success = frame.confirm() == Confirm::NoError;
        // Find the object currently transmitting to this GA. Correlating by group
        // address (rather than a send-order queue) keeps the state in the object's
        // own flag — no unbounded bookkeeping if a confirmation never arrives.
        for asap in 1..=self.group_objects.count() {
            let is_match = self
                .group_objects
                .get(asap)
                .is_some_and(|go| go.comm_flag() == ComFlag::Transmitting)
                && self.resolve_group_address(asap) == Some(ga);
            if is_match {
                if let Some(go) = self.group_objects.get_mut(asap) {
                    go.transmit_done(success);
                }
                break;
            }
        }
    }

    /// Load the group object table and reinitialize GO data buffers.
    /// C++ ref: `GroupObjectTableObject::initGroupObjects`.
    pub fn load_group_object_table(&mut self, data: &[u8]) {
        self.group_object_table.load(data);
        self.group_objects
            .reinitialize_from_table(&self.group_object_table);
    }

    /// Queue read requests for all group objects with the I-flag (read on init) set.
    /// Should be called after tables are loaded (ETS programming or restore).
    pub fn init_read_requests(&mut self) {
        let count = self.group_object_table.entry_count();
        for asap in 1..=count {
            if let Some(desc) = self.group_object_table.get_descriptor(asap)
                && desc.communication_enable()
                && desc.read_on_init()
                && let Some(go) = self.group_objects.get_mut(asap)
            {
                go.request_object_read();
            }
        }
    }

    /// Take the next outgoing CEMI frame.
    pub fn next_outgoing_frame(&mut self) -> Option<CemiFrame> {
        self.outbox.pop_front()
    }

    /// Check if the device is fully configured (all tables loaded).
    pub fn configured(&self) -> bool {
        use crate::property::LoadState;
        // System B activation gate (mirrors bau_systemB_device.cpp::configured):
        // group communication is enabled only when every downloadable table AND
        // the application program report Loaded. The group-object table is
        // logical-only on this device (compiled in) and initialized Loaded, so in
        // practice this reduces to addr table + assoc table + application program.
        self.addr_table_object.load_state() == LoadState::Loaded
            && self.assoc_table_object.load_state() == LoadState::Loaded
            && self.group_object_table_object.load_state() == LoadState::Loaded
            && self.app_program_object.load_state() == LoadState::Loaded
            && self
                .ap2
                .as_ref()
                .is_none_or(|app| app.load_state() == LoadState::Loaded)
    }

    /// Consume transport layer actions and convert them to outgoing frames.
    ///
    /// Loops until no actions remain: dispatching a connected indication (e.g. an
    /// `A_Restart`) can itself queue new transport actions (a `T_Disconnect`), and
    /// draining them in the same call emits the frame promptly instead of leaving
    /// it until the next poll. Terminates because no drained action re-queues
    /// unboundedly.
    fn drain_transport_actions(&mut self) {
        use crate::transport_layer::Action;
        loop {
            let actions = self.transport.take_actions();
            if actions.is_empty() {
                break;
            }
            for action in actions {
                match action {
                    Action::SendControl {
                        destination,
                        tpdu_type,
                        seq_no,
                    } => {
                        self.queue_control_frame(destination, tpdu_type, seq_no);
                    }
                    Action::SendDataConnected {
                        destination,
                        seq_no,
                        priority,
                        apdu,
                    } => {
                        self.queue_data_connected_frame(destination, seq_no, priority, &apdu);
                    }
                    Action::ConnectIndication { .. }
                    | Action::ConnectConfirm { .. }
                    | Action::DisconnectIndication { .. }
                    | Action::DataConnectedConfirm => {}
                    Action::DataConnectedIndication {
                        source,
                        priority: _,
                        apdu,
                    } => {
                        // Connected data received — parse and dispatch
                        if let Ok(parsed) = application_layer::parse_raw_apdu(&apdu) {
                            // Create a minimal frame for dispatch_indication (source needed)
                            self.dispatch_connected_indication(source, parsed);
                        }
                    }
                }
            }
        }
    }

    /// Dispatch a connected-mode indication (from transport layer).
    fn dispatch_connected_indication(
        &mut self,
        source: IndividualAddress,
        indication: AppIndication,
    ) {
        // Connected indications don't have a CemiFrame, so we create a dummy
        // for handlers that need the source address.
        let dst = DestinationAddress::Individual(self.individual_address());
        let dummy_frame =
            CemiFrame::new_l_data(MessageCode::LDataInd, source, dst, Priority::System, &[]);
        self.answering_connection = Some(source);
        self.dispatch_indication(&dummy_frame, source, indication);
        self.answering_connection = None;
    }

    /// Set the memory area (for `MemoryRead`/`MemoryWrite` from ETS).
    pub fn set_memory_area(&mut self, data: Vec<u8>) {
        self.memory_area = data;
    }

    /// Get the memory area (for persistence after ETS programming).
    pub fn memory_area(&self) -> &[u8] {
        &self.memory_area
    }

    /// Serialize the full device state for persistence.
    ///
    /// See [the layout](crate::bau_persistence::save_bau_state) for AP1 and dual-program formats.
    pub fn save(&self) -> Vec<u8> {
        crate::bau_persistence::save_bau_state(self)
    }

    /// Restore device state from persisted data.
    ///
    /// After restoring, the address and association tables are automatically
    /// parsed from the memory area if their table objects are in `Loaded` state.
    ///
    /// # Errors
    ///
    /// Returns [`PersistenceError`](crate::bau_persistence::PersistenceError) if
    /// the data is truncated, a table object is invalid, or the declared memory
    /// length exceeds the available data.
    pub fn restore(&mut self, data: &[u8]) -> Result<(), crate::bau_persistence::PersistenceError> {
        crate::bau_persistence::restore_bau_state(self, data)
    }

    /// Load tables from the memory area at the given offsets.
    pub fn load_tables_from_memory(
        &mut self,
        addr_table_offset: usize,
        addr_table_len: usize,
        assoc_table_offset: usize,
        assoc_table_len: usize,
    ) {
        if addr_table_offset + addr_table_len <= self.memory_area.len() {
            self.address_table
                .load(&self.memory_area[addr_table_offset..addr_table_offset + addr_table_len]);
        }
        if assoc_table_offset + assoc_table_len <= self.memory_area.len() {
            self.association_table
                .load(&self.memory_area[assoc_table_offset..assoc_table_offset + assoc_table_len]);
        }
    }

    // ── Handlers ──────────────────────────────────────────────

    fn handle_group_value_write(&mut self, frame: &CemiFrame, data: &[u8]) {
        self.update_group_object_from_bus(frame, data, GroupObjectDescriptor::write_enable);
    }

    /// Handle `GroupValueResponse` — checks `update_enable` (A-flag) instead of `write_enable`.
    /// C++ ref: `groupValueReadAppLayerConfirm` checks `responseUpdateEnable()`.
    fn handle_group_value_response(&mut self, frame: &CemiFrame, data: &[u8]) {
        self.update_group_object_from_bus(frame, data, GroupObjectDescriptor::update_enable);
    }

    /// Shared logic for `GroupValueWrite` and `GroupValueResponse`.
    ///
    /// `check_flag` selects the descriptor flag to test (`write_enable` vs `update_enable`).
    fn update_group_object_from_bus(
        &mut self,
        frame: &CemiFrame,
        data: &[u8],
        check_flag: impl Fn(GroupObjectDescriptor) -> bool,
    ) {
        let ga_raw = frame.destination_address_raw();
        let Some(tsap) = self.address_table.get_tsap(ga_raw) else {
            return;
        };
        for asap in self.association_table.asaps_for_tsap(tsap) {
            if let Some(desc) = self.group_object_table.get_descriptor(asap)
                && (!desc.communication_enable() || !check_flag(desc))
            {
                continue;
            }
            if let Some(go) = self.group_objects.get_mut(asap) {
                go.value_from_bus(data);
            }
        }
    }

    fn handle_group_value_read(&mut self, frame: &CemiFrame) {
        let ga_raw = frame.destination_address_raw();
        let Some(tsap) = self.address_table.get_tsap(ga_raw) else {
            return;
        };
        for asap in self.association_table.asaps_for_tsap(tsap) {
            // Check communication and read flags (C++ ref: groupValueReadIndication)
            if let Some(desc) = self.group_object_table.get_descriptor(asap)
                && (!desc.communication_enable() || !desc.read_enable())
            {
                continue;
            }
            if let Some(go) = self.group_objects.get(asap)
                && go.initialized()
            {
                let data = go.value_ref().to_vec();
                let _ = self.queue_group_value_response(ga_raw, go.dpt(), &data);
                return;
            }
        }
    }

    /// Try to intercept a table-object property read (`LoadStateControl`, `TableReference`, `McbTable`).
    ///
    /// Returns `Some(data)` if the property was intercepted, `None` otherwise.
    fn try_intercept_table_property(
        &self,
        object_index: u8,
        pid: PropertyId,
        start_index: u16,
    ) -> Option<Vec<u8>> {
        if start_index != 1 {
            return None;
        }
        let to = self.table_object(object_index)?;
        match pid {
            PropertyId::LoadStateControl => Some(vec![to.load_state() as u8]),
            PropertyId::TableReference => Some(to.table_reference().to_be_bytes().to_vec()),
            PropertyId::McbTable => Some(to.mcb_table(&self.memory_area).to_vec()),
            // Serve the live load error from the table object's own state (so it
            // reflects a real download fault), for every table object including
            // the address/association tables whose bare InterfaceObjects carry no
            // static ErrorCode property.
            PropertyId::ErrorCode => Some(vec![to.error_code() as u8]),
            _ => None,
        }
    }

    fn handle_property_read(
        &mut self,
        source: IndividualAddress,
        object_index: u8,
        property_id: u8,
        count: u8,
        start_index: u16,
    ) {
        let Ok(pid) = PropertyId::try_from(property_id) else {
            self.queue_property_response(source, object_index, property_id, 0, start_index, &[]);
            return;
        };

        // Intercept table-object properties (LoadStateControl, TableReference, McbTable)
        if let Some(data) = self.try_intercept_table_property(object_index, pid, start_index) {
            self.queue_property_response(source, object_index, property_id, 1, start_index, &data);
            return;
        }

        let Some(obj) = self.objects.get(object_index as usize) else {
            self.queue_property_response(source, object_index, property_id, 0, start_index, &[]);
            return;
        };

        // BAU-4: startIndex=0 returns current element count (C++ ref convention)
        if start_index == 0 {
            let elem_count = obj.property(pid).map_or(0u16, Property::max_elements);
            self.queue_property_response(
                source,
                object_index,
                property_id,
                1,
                0,
                &elem_count.to_be_bytes(),
            );
            return;
        }

        let mut data = Vec::new();
        let read_count = obj.read_property(pid, start_index, count, &mut data);
        // Always send response — count=0 signals error (C++ ref behavior)
        self.queue_property_response(
            source,
            object_index,
            property_id,
            read_count,
            start_index,
            &data,
        );
    }

    fn handle_property_write(
        &mut self,
        source: IndividualAddress,
        object_index: u8,
        property_id: u8,
        count: u8,
        start_index: u16,
        data: &[u8],
    ) {
        let Ok(pid) = PropertyId::try_from(property_id) else {
            return;
        };

        // Intercept LoadStateControl writes for table objects
        if pid == PropertyId::LoadStateControl {
            let mem_len = self.memory_area.len();
            if let Some(to) = self.table_object_mut(object_index) {
                let (loaded, fill) = to.handle_load_event(data, mem_len);
                // Reserve even without prefill: ETS may allocate several segments
                // before the first memory write.
                let end = to.data_offset() as usize + to.data_size() as usize;
                if end > mem_len && end <= MAX_MEMORY_SIZE {
                    self.memory_area.resize(end, 0);
                }
                self.apply_fill(fill);
                if loaded {
                    self.reload_runtime_table(object_index);
                }
            }
            // Send read-back response with current load state
            self.handle_property_read(source, object_index, property_id, count, start_index);
            return;
        }

        if let Some(obj) = self.objects.get_mut(object_index as usize) {
            obj.write_property(pid, start_index, count, data);
        }
        // C++ ref: always send read-back response after write (ETS expects confirmation)
        self.handle_property_read(source, object_index, property_id, count, start_index);
    }

    /// Read `len` bytes at `addr` from the memory area, or `None` if out of
    /// range. Uses checked arithmetic so an attacker-influenced `addr + len`
    /// (e.g. a 32-bit extended-memory address) cannot wrap and bypass the bound.
    fn mem_slice(&self, addr: usize, len: usize) -> Option<&[u8]> {
        let end = addr.checked_add(len)?;
        self.memory_area.get(addr..end)
    }

    fn handle_memory_read(&mut self, source: IndividualAddress, count: u8, address: u16) {
        // Always send response — empty data on out-of-bounds (C++ ref behavior).
        // The request's count has 6 bits but a response can report at most 15
        // octets, so a longer read is peer-supplied nonsense and is answered
        // like an unreadable range instead of with a response whose count no
        // longer matches its data.
        let data = if usize::from(count) > application_layer::MEMORY_RESPONSE_MAX_LEN {
            Vec::new()
        } else {
            self.mem_slice(address as usize, count as usize)
                .map_or_else(Vec::new, <[u8]>::to_vec)
        };
        self.queue_memory_response(source, address, &data);
    }

    fn handle_memory_write(&mut self, address: u16, data: &[u8]) {
        self.write_to_memory(address as usize, data);
    }

    fn handle_restart_master_reset(&mut self, source: IndividualAddress, erase_code: u8) {
        let error_code = Self::master_reset_error_code(erase_code);
        let process_time = if error_code == RESTART_ERROR_CODE_OK {
            RESTART_PROCESS_TIME_DEFAULT
        } else {
            RESTART_PROCESS_TIME_ZERO
        };

        // Send the response first — ETS waits for the RestartMasterResetResponse
        // before the connection drops (mirrors the C++ restartResponse ordering).
        let payload = application_layer::encode_restart_response(error_code, process_time);
        self.queue_individual_frame(source, Priority::System, &payload);

        if error_code != RESTART_ERROR_CODE_OK {
            return; // Unsupported erase code: no reset, no restart.
        }

        self.apply_master_reset(erase_code);
        // A master reset reboots in the C++ reference; the soft-device analogue is
        // to flag the host and drop the connection (as a basic restart does).
        self.restart_pending = true;
        self.transport.disconnect_request();
    }

    /// Validate a master-reset erase code (mirrors
    /// `bau_systemB.cpp::checkmasterResetValidity`): codes 1..=7 are supported
    /// (error `0x00`); anything else (including `Void` = 0) is unsupported (`0x02`).
    const fn master_reset_error_code(erase_code: u8) -> u8 {
        match erase_code {
            ERASE_CONFIRMED_RESTART..=ERASE_FACTORY_RESET_WITHOUT_IA => RESTART_ERROR_CODE_OK,
            _ => RESTART_ERROR_CODE_UNSUPPORTED,
        }
    }

    /// Apply the reset scope for a validated erase code. The C++ reference stubs
    /// the actual erasure (returns success without wiping); this performs a
    /// conservative, per-code reset. Confirmed restart never erases.
    fn apply_master_reset(&mut self, erase_code: u8) {
        #[expect(
            clippy::match_same_arms,
            reason = "ConfirmedRestart is an explicit documented no-op, distinct \
                      from the unreachable catch-all for pre-validated codes"
        )]
        match erase_code {
            ERASE_CONFIRMED_RESTART => {} // Restart only — no data reset.
            ERASE_RESET_IA => {
                device_object::set_individual_address(
                    self.device_mut(),
                    DEFAULT_INDIVIDUAL_ADDRESS,
                );
            }
            ERASE_RESET_LINKS => self.reset_link_tables(),
            ERASE_RESET_AP | ERASE_RESET_PARAM => {
                self.reset_applications();
            }
            // Factory reset: full configuration wipe. FactoryReset(2) also clears
            // the individual address; FactoryResetWithoutIA(7) keeps it.
            ERASE_FACTORY_RESET | ERASE_FACTORY_RESET_WITHOUT_IA => {
                self.reset_link_tables();
                self.reset_applications();
                self.memory_area.clear();
                if erase_code == ERASE_FACTORY_RESET {
                    device_object::set_individual_address(
                        self.device_mut(),
                        DEFAULT_INDIVIDUAL_ADDRESS,
                    );
                }
            }
            _ => {}
        }
    }

    const fn reset_applications(&mut self) {
        self.app_program_object = TableObject::new();
        if let Some(app) = &mut self.ap2 {
            *app = TableObject::new();
        }
    }

    /// Reset the group-link tables (address + association) and their load-state
    /// objects to unloaded/empty.
    fn reset_link_tables(&mut self) {
        self.addr_table_object = TableObject::new();
        self.assoc_table_object = TableObject::new();
        self.address_table = AddressTable::new();
        self.association_table = AssociationTable::new();
    }

    fn handle_property_description_read(
        &mut self,
        source: IndividualAddress,
        object_index: u8,
        property_id: u8,
        property_index: u8,
    ) {
        // System B: TSAP and ASAP are both 16-bit. The table itself is memory-backed.
        if object_index == OBJ_ASSOC_TABLE && property_id == PropertyId::Table as u8 {
            let payload = application_layer::encode_property_description_response(
                object_index,
                property_id,
                property_index,
                false,
                PropertyDataType::Generic04 as u8,
                0xfff,
                0,
            );
            self.queue_individual_frame(source, Priority::System, &payload);
            return;
        }
        let Some(obj) = self.objects.get(object_index as usize) else {
            self.queue_property_description_error(
                source,
                object_index,
                property_id,
                property_index,
            );
            return;
        };

        if let Some((idx, desc)) = obj.read_property_description(property_id, property_index) {
            let payload = application_layer::encode_property_description_response(
                object_index,
                desc.id as u8,
                idx,
                desc.write_enable,
                desc.data_type as u8,
                desc.max_elements,
                desc.access as u8,
            );
            self.queue_individual_frame(source, Priority::System, &payload);
        } else {
            self.queue_property_description_error(
                source,
                object_index,
                property_id,
                property_index,
            );
        }
    }

    fn handle_property_ext_description_read(
        &mut self,
        source: IndividualAddress,
        object_type: u16,
        object_instance: u16,
        property_id: u16,
        description_type: u8,
        property_index: u16,
    ) {
        // C++ ref: only descriptionType 0 is supported
        if description_type != 0 {
            return;
        }
        // C++ ref: propertyId and propertyIndex must fit in u8
        let Ok(prop_id) = u8::try_from(property_id) else {
            return;
        };
        let Ok(prop_idx) = u8::try_from(property_index) else {
            return;
        };

        let desc = self
            .find_object_by_type(object_type, object_instance)
            .and_then(|idx| self.objects.get(idx as usize))
            .and_then(|obj| obj.read_property_description(prop_id, prop_idx));

        let desc = desc.map(|(_, d)| d).unwrap_or_default();

        let payload = application_layer::encode_property_ext_description_response(
            object_type,
            object_instance,
            property_id,
            property_index,
            description_type,
            desc,
        );
        self.queue_individual_frame(source, Priority::System, &payload);
    }

    fn handle_memory_ext_read(&mut self, source: IndividualAddress, count: u8, address: u32) {
        let (return_code, data) = self
            .mem_slice(address as usize, count as usize)
            .map_or_else(
                || (MEM_EXT_RETURN_ERROR, Vec::new()), // out of range
                |slice| (MEM_EXT_RETURN_OK, slice.to_vec()),
            );
        let payload =
            application_layer::encode_memory_ext_read_response(return_code, address, &data);
        self.queue_individual_frame(source, Priority::System, &payload);
    }

    fn handle_memory_ext_write(&mut self, source: IndividualAddress, address: u32, data: &[u8]) {
        if !self.write_to_memory(address as usize, data) {
            return;
        }
        let payload =
            application_layer::encode_memory_ext_write_response(MEM_EXT_RETURN_OK, address);
        self.queue_individual_frame(source, Priority::System, &payload);
    }

    fn handle_individual_address_serial_number_read(&mut self, serial: [u8; 6]) {
        let device_serial = device_object::serial_number(self.device());
        if serial == device_serial {
            let payload = application_layer::encode_individual_address_serial_number_response(
                serial,
                DOMAIN_ADDRESS_IP,
            );
            // Respond as broadcast
            self.queue_broadcast_frame(&payload);
        }
    }

    fn handle_individual_address_serial_number_write(&mut self, serial: [u8; 6], address: u16) {
        let device_serial = device_object::serial_number(self.device());
        if serial == device_serial {
            device_object::set_individual_address(self.device_mut(), address);
        }
    }

    fn handle_system_network_parameter_read(
        &mut self,
        object_type: u16,
        property_id: u16,
        test_info: &[u8],
    ) {
        // KNX 3/5/2: only answer the serial-number-by-programming-mode operand
        // (test_info[1]; test_info[0] is 4 reserved bits), for the device serial
        // number, and ONLY while in programming mode. Without the operand+prog-mode
        // gate every unprogrammed device on the bus would answer this broadcast.
        let operand = test_info.get(1).copied().unwrap_or(0);
        if operand == NM_READ_SERIAL_BY_PROG_MODE
            && object_type == OBJECT_TYPE_DEVICE
            && property_id == PID_SERIAL_NUMBER
            && device_object::prog_mode(self.device())
        {
            let serial = device_object::serial_number(self.device());
            let payload = application_layer::encode_system_network_parameter_response(
                object_type,
                property_id,
                test_info,
                &serial,
            );
            self.queue_broadcast_frame(&payload);
        }
    }

    fn queue_authorize_response(&mut self, destination: IndividualAddress, level: u8) {
        let payload = application_layer::encode_authorize_response(level);
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    fn queue_key_response(&mut self, destination: IndividualAddress, level: u8) {
        let payload = application_layer::encode_key_response(level);
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    fn queue_function_property_state_response(
        &mut self,
        destination: IndividualAddress,
        object_index: u8,
        property_id: u8,
        result: &[u8],
    ) {
        let payload = application_layer::encode_function_property_state_response(
            object_index,
            property_id,
            result,
        );
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    fn queue_adc_response(&mut self, destination: IndividualAddress, channel: u8, _count: u8) {
        // No ADC hardware: the response read-count and value are both 0 (the C++
        // reference hardcodes read-count 0 rather than echoing the request count).
        let payload = application_layer::encode_adc_response(channel, 0, ADC_VALUE_DEFAULT);
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    /// Find an interface object index by object type and instance number.
    ///
    /// The object instance is **1-based** on the wire (instance 1 = the first
    /// object of that type), per KNX extended-property services. The C++ reference
    /// ignores the instance entirely (one object per type), so matching the first
    /// object for instance 1 is the faithful behavior; higher instances select
    /// further objects of the same type if present.
    fn find_object_by_type(&self, object_type: u16, instance: u16) -> Option<u8> {
        let target = crate::interface_object::ObjectType::try_from(object_type).ok()?;
        let mut instance_count = 0u16;
        for (i, obj) in self.objects.iter().enumerate() {
            let Ok(idx) = u8::try_from(i) else { break };
            if obj.object_type() == target {
                instance_count += 1;
                if instance_count == instance {
                    return Some(idx);
                }
            }
        }
        None
    }

    fn handle_property_value_ext_read(
        &mut self,
        source: IndividualAddress,
        object_type: u16,
        object_instance: u16,
        property_id: u16,
        count: u8,
        start_index: u16,
    ) {
        let obj_idx = self.find_object_by_type(object_type, object_instance);
        if let Some(idx) = obj_idx {
            // Delegate to standard property read logic
            let Ok(pid) = u8::try_from(property_id) else {
                self.queue_ext_property_error(
                    source,
                    object_type,
                    object_instance,
                    property_id,
                    start_index,
                );
                return;
            };
            let Ok(pid_enum) = PropertyId::try_from(pid) else {
                self.queue_ext_property_error(
                    source,
                    object_type,
                    object_instance,
                    property_id,
                    start_index,
                );
                return;
            };
            if let Some(obj) = self.objects.get(idx as usize) {
                let mut buf = Vec::new();
                let read_count = obj.read_property(pid_enum, start_index, count, &mut buf);
                let payload = application_layer::encode_property_value_ext_response(
                    object_type,
                    object_instance,
                    property_id,
                    read_count,
                    start_index,
                    &buf,
                );
                self.queue_individual_frame(source, Priority::System, &payload);
                return;
            }
        }
        // Object not found — respond with count=0
        self.queue_ext_property_error(
            source,
            object_type,
            object_instance,
            property_id,
            start_index,
        );
    }

    fn handle_property_value_ext_write(
        &mut self,
        source: IndividualAddress,
        params: &ExtPropertyParams,
        data: &[u8],
        confirmed: bool,
    ) {
        let return_code = self.apply_ext_property_write(params, data);
        if confirmed {
            // Confirm with a PropertyValueExtWriteConResponse carrying the return
            // code (NOT a PropertyValueExtResponse) — matching the C++ reference.
            let payload = application_layer::encode_property_value_ext_write_con_response(
                params.object_type,
                params.object_instance,
                params.property_id,
                params.count,
                params.start_index,
                return_code,
            );
            self.queue_individual_frame(source, Priority::System, &payload);
        }
    }

    /// Apply an extended property write and return the KNX return code:
    /// - `0x00` `Success`;
    /// - `0xFD` `AddressVoid` when the object or property does not exist;
    /// - `0xFB` `AccessReadOnly` when the property exists but is read-only;
    /// - `0xFF` `GenericError` when a writable property rejects the request
    ///   (e.g. out-of-range start index or too-short data).
    fn apply_ext_property_write(&mut self, params: &ExtPropertyParams, data: &[u8]) -> u8 {
        let Some(idx) = self.find_object_by_type(params.object_type, params.object_instance) else {
            return RETURN_CODE_ADDRESS_VOID;
        };
        let Ok(pid) = u8::try_from(params.property_id) else {
            return RETURN_CODE_ADDRESS_VOID;
        };
        let Ok(pid_enum) = PropertyId::try_from(pid) else {
            return RETURN_CODE_ADDRESS_VOID;
        };
        let Some(obj) = self.objects.get_mut(idx as usize) else {
            return RETURN_CODE_ADDRESS_VOID;
        };
        // Distinguish a missing resource (AddressVoid) from an existing property
        // that rejects the write — the latter is a read-only violation or a bad
        // request, never "address does not exist".
        let Some(writable) = obj.property(pid_enum).map(Property::write_enable) else {
            return RETURN_CODE_ADDRESS_VOID;
        };
        if !writable {
            return RETURN_CODE_ACCESS_READ_ONLY;
        }
        if obj.write_property(pid_enum, params.start_index, params.count, data) > 0 {
            RETURN_CODE_SUCCESS
        } else {
            RETURN_CODE_WRITE_FAILED
        }
    }

    /// Apply a fill request from `AdditionalLoadControls` to the memory area.
    fn apply_fill(&mut self, fill: Option<(u32, u32, u8)>) {
        if let Some((offset, size, fill_byte)) = fill {
            let start = offset as usize;
            let end = start + size as usize;
            if end > MAX_MEMORY_SIZE {
                return;
            }
            if end > self.memory_area.len() {
                self.memory_area.resize(end, 0);
            }
            self.memory_area[start..end].fill(fill_byte);
        }
    }

    /// Reload the runtime table (address/association) from memory after ETS load completes.
    fn reload_runtime_table(&mut self, object_index: u8) {
        match object_index {
            OBJ_ADDR_TABLE => {
                let tbl_data = self.addr_table_object.data(&self.memory_area).to_vec();
                self.address_table.load(&tbl_data);
            }
            OBJ_ASSOC_TABLE => {
                let tbl_data = self.assoc_table_object.data(&self.memory_area).to_vec();
                self.association_table.load(&tbl_data);
            }
            _ => {} // Application program has no runtime table to reload
        }
    }

    // ── Frame builders ────────────────────────────────────────

    fn queue_group_value_write(&mut self, ga: u16, dpt: Option<Dpt>, data: &[u8]) -> bool {
        let Ok(payload) = application_layer::encode::encode_group_value_write_for_dpt(dpt, data)
        else {
            return false;
        };
        self.queue_group_frame(ga, Priority::Low, &payload);
        true
    }

    fn queue_group_value_read(&mut self, ga: u16) {
        let payload = application_layer::encode_group_value_read();
        self.queue_group_frame(ga, Priority::Low, &payload);
    }

    fn queue_group_value_response(&mut self, ga: u16, dpt: Option<Dpt>, data: &[u8]) -> bool {
        let Ok(payload) = application_layer::encode::encode_group_value_response_for_dpt(dpt, data)
        else {
            return false;
        };
        self.queue_group_frame(ga, Priority::Low, &payload);
        true
    }

    fn queue_individual_address_response(&mut self) {
        let payload = application_layer::encode_individual_address_response();
        self.queue_group_frame(BROADCAST_GA, Priority::System, &payload);
    }

    fn queue_device_descriptor_response(&mut self, destination: IndividualAddress) {
        let mut bytes = Vec::new();
        self.device()
            .read_property(PropertyId::DeviceDescriptor, 1, 1, &mut bytes);
        let mask = bytes
            .as_slice()
            .try_into()
            .map_or(MASK_VERSION_IP, u16::from_be_bytes);
        let payload = application_layer::encode_device_descriptor_response(mask);
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    /// Respond to unsupported `DeviceDescriptorRead` with type 0x3F (C++ ref behavior).
    fn queue_device_descriptor_unsupported(&mut self, destination: IndividualAddress) {
        let payload = application_layer::encode_device_descriptor_unsupported();
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    fn queue_property_response(
        &mut self,
        destination: IndividualAddress,
        object_index: u8,
        property_id: u8,
        count: u8,
        start_index: u16,
        data: &[u8],
    ) {
        let payload = application_layer::encode_property_response(
            object_index,
            property_id,
            count,
            start_index,
            data,
        );
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    fn queue_memory_response(&mut self, destination: IndividualAddress, address: u16, data: &[u8]) {
        let payload = application_layer::encode_memory_response(address, data);
        self.queue_individual_frame(destination, Priority::System, &payload);
    }

    /// Echo the selector for correlation; zero max elements signals absence.
    fn queue_property_description_error(
        &mut self,
        source: IndividualAddress,
        object_index: u8,
        pid: u8,
        index: u8,
    ) {
        let payload = application_layer::encode_property_description_response(
            object_index,
            pid,
            index,
            false,
            0,
            0,
            0,
        );
        self.queue_individual_frame(source, Priority::System, &payload);
    }

    /// Send an extended property value error response (count=0 signals error).
    fn queue_ext_property_error(
        &mut self,
        source: IndividualAddress,
        object_type: u16,
        object_instance: u16,
        property_id: u16,
        start_index: u16,
    ) {
        let payload = application_layer::encode_property_value_ext_response(
            object_type,
            object_instance,
            property_id,
            0,
            start_index,
            &[],
        );
        self.queue_individual_frame(source, Priority::System, &payload);
    }

    // ── Shared helpers ─────────────────────────────────────────

    /// Grow-and-copy into the memory area. Returns `false` if the write
    /// would exceed `MAX_MEMORY_SIZE`.
    fn write_to_memory(&mut self, addr: usize, data: &[u8]) -> bool {
        let needed = addr + data.len();
        if needed > MAX_MEMORY_SIZE {
            return false;
        }
        if needed > self.memory_area.len() {
            self.memory_area.resize(needed, 0);
        }
        self.memory_area[addr..addr + data.len()].copy_from_slice(data);
        true
    }

    // ── Shared frame helpers ──────────────────────────────────

    fn queue_group_frame(&mut self, ga: u16, priority: Priority, payload: &[u8]) {
        let src = self.individual_address();
        let dst = DestinationAddress::Group(GroupAddress::from_raw(ga));
        self.outbox.push_back(CemiFrame::new_l_data(
            MessageCode::LDataReq,
            src,
            dst,
            priority,
            payload,
        ));
    }

    fn queue_broadcast_frame(&mut self, payload: &[u8]) {
        self.queue_group_frame(BROADCAST_GA, Priority::System, payload);
    }

    fn queue_individual_frame(
        &mut self,
        destination: IndividualAddress,
        priority: Priority,
        payload: &[u8],
    ) {
        if self.answering_connection == Some(destination) {
            // The request came over a connection: answer on it. The transport
            // layer numbers the frame, waits for the acknowledgement and repeats
            // it; `drain_transport_actions` turns its action into the frame.
            self.transport
                .data_connected_request(priority, payload.to_vec(), self.now_ms);
            return;
        }
        let src = self.individual_address();
        let dst = DestinationAddress::Individual(destination);
        self.outbox.push_back(CemiFrame::new_l_data(
            MessageCode::LDataReq,
            src,
            dst,
            priority,
            payload,
        ));
    }

    fn queue_control_frame(
        &mut self,
        destination: IndividualAddress,
        tpdu_type: knx_rs_core::message::TpduType,
        seq_no: u8,
    ) {
        let src = self.individual_address();
        let dst = DestinationAddress::Individual(destination);
        let payload = knx_rs_core::tpdu::encode_control(tpdu_type, seq_no);
        self.outbox.push_back(CemiFrame::new_l_data(
            MessageCode::LDataReq,
            src,
            dst,
            Priority::System,
            &payload,
        ));
    }

    fn queue_data_connected_frame(
        &mut self,
        destination: IndividualAddress,
        seq_no: u8,
        priority: Priority,
        apdu: &[u8],
    ) {
        let src = self.individual_address();
        let dst = DestinationAddress::Individual(destination);
        let payload = knx_rs_core::tpdu::encode_data_connected(seq_no, apdu);
        self.outbox.push_back(CemiFrame::new_l_data(
            MessageCode::LDataReq,
            src,
            dst,
            priority,
            &payload,
        ));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::device_object;
    use crate::property::LoadState;
    use knx_rs_core::dpt::{DPT_SCALING, DPT_VALUE_1_UCOUNT};

    fn test_bau() -> Bau {
        let device =
            device_object::new_device_object([0x00, 0xFA, 0x01, 0x02, 0x03, 0x04], [0x00; 6]);
        let mut bau = Bau::new(device, 3, 1);
        device_object::set_individual_address(bau.device_mut(), 0x1101);

        bau.address_table
            .load(&[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]);
        bau.association_table
            .load(&[0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02]);
        bau
    }

    /// Drive the address, association, and application-program table objects to
    /// `Loaded` — the minimum for `configured()` (the group-object table is
    /// logical-Loaded from construction). Use in fixtures that need the device
    /// activated without exercising a full download.
    fn mark_configured(bau: &mut Bau) {
        for to in [
            &mut bau.addr_table_object,
            &mut bau.assoc_table_object,
            &mut bau.app_program_object,
        ] {
            to.handle_load_event(&[1], 0); // StartLoading
            to.handle_load_event(&[2], 0); // LoadCompleted
        }
    }

    const SRC_1102: IndividualAddress = IndividualAddress::from_raw(0x1102);
    const SRC_1101: IndividualAddress = IndividualAddress::from_raw(0x1101);

    #[test]
    fn group_value_write_updates_go() {
        let mut bau = test_bau();
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xBC, 0xE0, 0x11, 0x02, 0x08, 0x01, 0x01, 0x00, 0x81,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Updated
        );
        assert_eq!(bau.group_objects().get(1).unwrap().value_ref(), &[0x01]);
    }

    #[test]
    fn group_value_read_sends_response() {
        let mut bau = test_bau();
        let go = bau.group_objects.get_mut(1).unwrap();
        go.set_dpt(DPT_VALUE_1_UCOUNT);
        go.write_value_no_send(&[42]);
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xBC, 0xE0, 0x11, 0x02, 0x08, 0x01, 0x01, 0x00, 0x00,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        let response = bau.next_outgoing_frame().unwrap();
        assert_eq!(response.payload(), &[0x00, 0x40, 42]);
    }

    #[test]
    fn poll_sends_pending_writes() {
        let mut bau = test_bau();
        // Mark tables as loaded so configured() returns true
        mark_configured(&mut bau);

        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .write_value(&[1]);
        bau.poll(0);
        let frame = bau.next_outgoing_frame().unwrap();
        assert_eq!(frame.destination_address_raw(), 0x0801);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Transmitting
        );
    }

    #[test]
    fn poll_keeps_low_byte_sized_dpt_values_out_of_the_apci_field() {
        let mut bau = test_bau();
        mark_configured(&mut bau);

        let go = bau.group_objects_mut().get_mut(1).unwrap();
        go.set_dpt(DPT_SCALING);
        go.write_value(&[42]);

        bau.poll(0);
        let frame = bau.next_outgoing_frame().unwrap();
        assert_eq!(frame.payload(), &[0x00, 0x80, 42]);
        assert_eq!(frame.npdu_length(), 2);
    }

    #[test]
    fn prog_mode_address_write() {
        let mut bau = test_bau();
        device_object::set_prog_mode(bau.device_mut(), true);
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0xE0, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0xC0, 0x11, 0x05,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        assert_eq!(bau.individual_address().raw(), 0x1105);
    }

    #[test]
    fn no_address_write_without_prog_mode() {
        let mut bau = test_bau();
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0xE0, 0x00, 0x00, 0x00, 0x00, 0x03, 0x00, 0xC0, 0x11, 0x05,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        assert_eq!(bau.individual_address().raw(), 0x1101);
    }

    #[test]
    fn property_read_by_object_index() {
        let mut bau = test_bau();
        // Object 0 is device, should have ObjectType = 0x0000
        // Simulate a PropertyValueRead for object 0, PID 1 (ObjectType)
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x05, 0x03, 0xD5, 0x00, 0x01, 0x10,
            0x01,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        let resp = bau.next_outgoing_frame().unwrap();
        // Response should be sent to 1.1.2 (the source of the request)
        assert_eq!(resp.destination_address_raw(), 0x1102);
    }

    #[test]
    fn memory_write_and_read() {
        let mut bau = test_bau();
        // MemoryWrite: 3 bytes at address 0x0000
        // APDU: [count|0x80=write] [addr_hi] [addr_lo] [data...]
        bau.handle_memory_write(0x0000, &[0xAA, 0xBB, 0xCC]);
        assert_eq!(&bau.memory_area[0..3], &[0xAA, 0xBB, 0xCC]);
    }

    #[test]
    fn connect_disconnect() {
        let mut bau = test_bau();
        // T_Connect from 1.1.2
        let connect = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x00, 0x80, 0x00,
        ])
        .unwrap();
        bau.process_frame(&connect, 0);
        assert!(
            bau.transport.state() == crate::transport_layer::State::OpenIdle
                && bau.transport.connection_address() == IndividualAddress::from_raw(0x1102)
        );

        // T_Disconnect
        let disconnect = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x00, 0x81, 0x00,
        ])
        .unwrap();
        bau.process_frame(&disconnect, 0);
        assert!(
            bau.transport.state() == crate::transport_layer::State::Closed
                && bau.transport.connection_address() == IndividualAddress::from_raw(0x1102)
        );
    }

    #[test]
    fn memory_write_grows_area() {
        let mut bau = test_bau();
        bau.handle_memory_write(0x0010, &[0x01, 0x02]);
        assert!(bau.memory_area.len() >= 0x12);
        assert_eq!(bau.memory_area[0x10], 0x01);
    }

    #[test]
    fn property_write_via_bau() {
        let mut bau = test_bau();
        bau.handle_property_write(SRC_1101, 0, 54, 1, 1, &[0x01]); // PID_PROG_MODE
        assert!(device_object::prog_mode(bau.device()));
        // BAU-2: write should produce a read-back response
        assert!(bau.next_outgoing_frame().is_some());
    }

    #[test]
    fn property_read_multi_object() {
        use crate::application_program::new_application_program_object;
        let mut bau = test_bau();
        let app_idx = bau.add_object(new_application_program_object()).unwrap();
        bau.handle_property_read(SRC_1102, app_idx, 1, 1, 1); // PID_OBJECT_TYPE
        assert!(bau.next_outgoing_frame().is_some());
    }

    #[test]
    fn device_descriptor_response_to_source() {
        let mut bau = test_bau();
        bau.queue_device_descriptor_response(SRC_1102);
        let resp = bau.next_outgoing_frame().unwrap();
        assert_eq!(resp.destination_address_raw(), 0x1102);
    }

    #[test]
    fn save_restore_roundtrip() {
        let mut bau = test_bau();

        // Simulate ETS programming: write some memory and mark tables as loaded
        bau.handle_memory_write(0x0000, &[0xAA, 0xBB, 0xCC]);

        // Manually set up address table object as loaded at offset 3, size 6
        bau.addr_table_object.handle_load_event(&[1], 0); // START_LOADING
        let alc = [0x03, 0x0B, 0x00, 0x00, 0x00, 0x06, 0x01, 0x00]; // alloc 6 bytes
        bau.addr_table_object.handle_load_event(&alc, 3);
        // Write address table data at offset 3
        bau.handle_memory_write(0x0003, &[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]); // 2 entries: 1/0/1, 1/0/2
        let (became_loaded, _fill) = bau.addr_table_object.handle_load_event(&[2], 9); // LOAD_COMPLETED
        assert!(became_loaded);
        let tbl_data = bau.addr_table_object.data(&bau.memory_area).to_vec();
        bau.address_table.load(&tbl_data);

        // Verify table works
        assert_eq!(bau.address_table.get_tsap(0x0801), Some(1));
        assert_eq!(bau.address_table.get_tsap(0x0802), Some(2));

        // Save
        let saved = bau.save();

        // Restore into a fresh BAU
        let mut bau2 = test_bau();
        bau2.restore(&saved).unwrap();

        // Verify tables are restored
        assert_eq!(bau2.address_table.get_tsap(0x0801), Some(1));
        assert_eq!(bau2.address_table.get_tsap(0x0802), Some(2));
        assert_eq!(
            bau2.memory_area(),
            &[0xAA, 0xBB, 0xCC, 0x00, 0x02, 0x08, 0x01, 0x08, 0x02]
        );
    }

    // ── BAU handler tests ─────────────────────────────────────

    fn handler_test_bau() -> Bau {
        let device =
            device_object::new_device_object([0x00, 0xFA, 0x01, 0x02, 0x03, 0x04], [0x00; 6]);
        let mut bau = Bau::new(device, 2, 2);
        device_object::set_individual_address(bau.device_mut(), 0x1101);
        bau
    }

    #[test]
    fn restart_master_reset_factory_clears_memory_but_confirmed_restart_does_not() {
        let mut bau = handler_test_bau();
        bau.handle_memory_write(0x0000, &[0xDE, 0xAD, 0xBE, 0xEF]);
        assert_eq!(bau.memory_area.len(), 4);

        // ConfirmedRestart (1) must NOT erase anything.
        bau.handle_restart_master_reset(SRC_1102, ERASE_CONFIRMED_RESTART);
        assert_eq!(
            bau.memory_area.len(),
            4,
            "confirmed restart must not clear memory"
        );

        // FactoryReset (2) wipes the parameter memory.
        bau.handle_restart_master_reset(SRC_1102, ERASE_FACTORY_RESET);
        assert!(bau.memory_area.is_empty());
    }

    #[test]
    fn restart_master_reset_resets_table_objects() {
        let mut bau = handler_test_bau();
        // Transition tables to Loaded state
        mark_configured(&mut bau);
        assert_eq!(bau.addr_table_object.load_state(), LoadState::Loaded);
        assert_eq!(bau.assoc_table_object.load_state(), LoadState::Loaded);

        // ConfirmedRestart leaves the load state intact.
        bau.handle_restart_master_reset(SRC_1102, ERASE_CONFIRMED_RESTART);
        assert_eq!(bau.addr_table_object.load_state(), LoadState::Loaded);

        // FactoryReset unloads every table object.
        bau.handle_restart_master_reset(SRC_1102, ERASE_FACTORY_RESET);
        assert_eq!(bau.addr_table_object.load_state(), LoadState::Unloaded);
        assert_eq!(bau.assoc_table_object.load_state(), LoadState::Unloaded);
        assert_eq!(bau.app_program_object.load_state(), LoadState::Unloaded);
    }

    #[test]
    fn restart_master_reset_sends_response() {
        let mut bau = handler_test_bau();
        bau.handle_restart_master_reset(SRC_1102, 1);
        let resp = bau
            .next_outgoing_frame()
            .expect("expected restart response");
        assert_eq!(resp.destination_address_raw(), 0x1102);
    }

    #[test]
    fn master_reset_validity_and_response_bytes() {
        // Erase codes 1..=7 are supported (error 0x00, process time 3); Void (0)
        // and >= 8 are unsupported (error 0x02, process time 0). The response
        // always sets the response bit (low APCI octet 0xA1).
        for code in 0u8..=9 {
            let mut bau = handler_test_bau();
            bau.handle_restart_master_reset(SRC_1102, code);
            let resp = bau.next_outgoing_frame().expect("a response frame");
            let p = resp.payload();
            assert_eq!(p[0], 0x03, "code {code}: APCI high byte");
            assert_eq!(p[1], 0xA1, "code {code}: response bit set");

            let supported =
                (ERASE_CONFIRMED_RESTART..=ERASE_FACTORY_RESET_WITHOUT_IA).contains(&code);
            let expected_err = if supported { 0x00 } else { 0x02 };
            let expected_pt: [u8; 2] = if supported {
                [0x00, 0x03]
            } else {
                [0x00, 0x00]
            };
            assert_eq!(p[2], expected_err, "code {code}: error byte");
            assert_eq!(&p[3..5], &expected_pt, "code {code}: process time");
        }
    }

    #[test]
    fn master_reset_per_code_scope() {
        // ResetIA (3): only the individual address is reset to the default.
        let mut bau = handler_test_bau();
        mark_configured(&mut bau);
        bau.handle_memory_write(0x0000, &[0xAA]);
        bau.handle_restart_master_reset(SRC_1102, ERASE_RESET_IA);
        assert_eq!(bau.individual_address().raw(), DEFAULT_INDIVIDUAL_ADDRESS);
        assert_eq!(
            bau.addr_table_object.load_state(),
            LoadState::Loaded,
            "ResetIA must not touch the link tables"
        );
        assert_eq!(bau.memory_area.len(), 1, "ResetIA must not clear memory");

        // ResetLinks (6): address + association tables are cleared, IA kept.
        let mut bau = handler_test_bau();
        mark_configured(&mut bau);
        let ia = bau.individual_address().raw();
        bau.handle_restart_master_reset(SRC_1102, ERASE_RESET_LINKS);
        assert_eq!(bau.addr_table_object.load_state(), LoadState::Unloaded);
        assert_eq!(bau.assoc_table_object.load_state(), LoadState::Unloaded);
        assert_eq!(
            bau.app_program_object.load_state(),
            LoadState::Loaded,
            "ResetLinks must not unload the application program"
        );
        assert_eq!(
            bau.individual_address().raw(),
            ia,
            "ResetLinks keeps the IA"
        );

        // ResetAP (4): only the application program is unloaded.
        let mut bau = handler_test_bau();
        mark_configured(&mut bau);
        bau.handle_restart_master_reset(SRC_1102, ERASE_RESET_AP);
        assert_eq!(bau.app_program_object.load_state(), LoadState::Unloaded);
        assert_eq!(
            bau.addr_table_object.load_state(),
            LoadState::Loaded,
            "ResetAP must not clear the link tables"
        );

        // FactoryResetWithoutIA (7): full wipe but the IA is preserved.
        let mut bau = handler_test_bau();
        mark_configured(&mut bau);
        let ia = bau.individual_address().raw();
        bau.handle_memory_write(0x0000, &[0xAA]);
        bau.handle_restart_master_reset(SRC_1102, ERASE_FACTORY_RESET_WITHOUT_IA);
        assert!(bau.memory_area.is_empty());
        assert_eq!(bau.addr_table_object.load_state(), LoadState::Unloaded);
        assert_eq!(
            bau.individual_address().raw(),
            ia,
            "FactoryResetWithoutIA keeps the IA"
        );
    }

    #[test]
    fn memory_write_and_read_roundtrip() {
        let mut bau = handler_test_bau();
        let data = [0x01, 0x02, 0x03, 0x04];
        bau.handle_memory_write(0x0010, &data);
        bau.handle_memory_read(SRC_1102, 4, 0x0010);

        let resp = bau
            .next_outgoing_frame()
            .expect("expected memory read response");
        // Payload: [apci_hi, apci_lo|count, addr_hi, addr_lo, data...]
        let payload = resp.payload();
        assert_eq!(&payload[4..8], &data);
    }

    #[test]
    fn memory_write_extends_memory() {
        let mut bau = handler_test_bau();
        assert!(bau.memory_area.is_empty());
        bau.handle_memory_write(0x0020, &[0xFF]);
        assert!(bau.memory_area.len() >= 0x21);
        assert_eq!(bau.memory_area[0x20], 0xFF);
    }

    #[test]
    fn memory_read_out_of_bounds() {
        let mut bau = handler_test_bau();
        // Memory is empty, reading should return empty data
        bau.handle_memory_read(SRC_1102, 4, 0x0000);
        let resp = bau
            .next_outgoing_frame()
            .expect("expected memory read response");
        // MemoryResponse with empty data: [apci_hi, apci_lo|0, addr_hi, addr_lo]
        let payload = resp.payload();
        assert_eq!(payload[1] & 0x0F, 0); // count nibble = 0
        assert_eq!(payload.len(), 4); // no data bytes appended
    }

    #[test]
    fn memory_read_count_beyond_the_response_field_is_answered_not_panicked() {
        const ETS: u16 = 0xFFB1;
        const DEV: u16 = 0x1101;
        // The A_Memory_Read count is 6 bits wide (up to 63), but the response
        // carries the number of octets in a 4-bit field (at most 15). The count
        // is peer-controlled, so a longer read must not trip an assertion; it is
        // answered like an unreadable range (number 0, no data).
        for count in [15_u8, 16, 17, 63] {
            let mut bau = test_bau();
            bau.handle_memory_write(0x0000, &[0xA5; 80]);

            // A_Memory_Read (APCI 0x200 | count) at address 0, connectionless.
            let apdu = [0x02, count, 0x00, 0x00];
            let frame = CemiFrame::parse(&ind_frame(ETS, DEV, &apdu)).unwrap();
            bau.process_frame(&frame, 0);

            let p = bau
                .next_outgoing_frame()
                .unwrap_or_else(|| panic!("count {count}: no memory response"))
                .payload()
                .to_vec();
            if count <= 15 {
                assert_eq!(usize::from(p[1] & 0x0F), usize::from(count));
                assert_eq!(p.len(), 4 + usize::from(count));
            } else {
                assert_eq!(p[1] & 0x0F, 0, "count {count}: number field");
                assert_eq!(p.len(), 4, "count {count}: no data octets");
            }
        }
    }

    #[test]
    fn connected_memory_write_and_read_round_trip() {
        // ETS programs a device over a transport connection. Basic memory
        // services pack their octet count into the low APCI byte, so the
        // connected path (encode_raw_apdu -> parse_raw_apdu) has to keep that
        // byte where the parser expects it.
        let mut bau = test_bau();
        open_connection(&mut bau);

        // Numbered A_Memory_Write, sequence 0: 4 octets to 0x0010.
        let write = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x07, 0x42, 0x84, 0x00, 0x10, 1, 2, 3,
            4,
        ])
        .unwrap();
        bau.process_frame(&write, 0);
        assert_eq!(
            bau.memory_area().get(0x10..0x14),
            Some(&[1, 2, 3, 4][..]),
            "connected A_Memory_Write must land at the addressed octets"
        );
        while bau.next_outgoing_frame().is_some() {}

        // Numbered A_Memory_Read, sequence 1: 4 octets from 0x0010.
        let read = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x03, 0x46, 0x04, 0x00, 0x10,
        ])
        .unwrap();
        bau.process_frame(&read, 0);
        let mut response = None;
        while let Some(f) = bau.next_outgoing_frame() {
            let p = f.payload();
            if p.len() >= 4 && p[0] & 0x03 == 0x02 && p[1] & 0xC0 == 0x40 {
                response = Some(p.to_vec());
            }
        }
        let p = response.expect("a connected A_Memory_Response");
        assert_eq!(p[1] & 0x0F, 4, "number of octets");
        assert_eq!(&p[2..], &[0x00, 0x10, 1, 2, 3, 4]);
    }

    #[test]
    fn a_connected_request_is_answered_on_the_connection() {
        // ETS asks over a transport connection; the answer has to come back as
        // numbered data on that connection (and be repeated until acknowledged),
        // not as a connectionless frame the connection never delivers.
        let mut bau = test_bau();
        open_connection(&mut bau);

        // Numbered A_DeviceDescriptor_Read (type 0), sequence 0, at t = 100 ms.
        let request = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x01, 0x43, 0x00,
        ])
        .unwrap();
        bau.process_frame(&request, 100);

        let mut answers = Vec::new();
        while let Some(f) = bau.next_outgoing_frame() {
            answers.push(f.payload().to_vec());
        }
        // The transport layer acknowledges the request (T_ACK, sequence 0) ...
        assert!(answers.contains(&vec![0xC2]), "T_ACK in {answers:02x?}");
        // ... and the descriptor goes out as numbered data, sequence 0.
        let numbered = |p: &&Vec<u8>| p[0] & 0xC0 == 0x40;
        let data: Vec<_> = answers.iter().filter(numbered).collect();
        assert_eq!(data.len(), 1, "numbered answers in {answers:02x?}");
        assert_eq!(*data[0], vec![0x43, 0x40, 0x57, 0xB0]);

        // Nobody acknowledges it: the transport layer repeats it.
        bau.poll(100 + 4_000);
        let mut again = Vec::new();
        while let Some(f) = bau.next_outgoing_frame() {
            again.push(f.payload().to_vec());
        }
        assert!(
            again.contains(&vec![0x43, 0x40, 0x57, 0xB0]),
            "repetition in {again:02x?}"
        );
    }

    #[test]
    fn memory_write_rejects_oversized() {
        let mut bau = handler_test_bau();
        // ext write beyond MAX_MEMORY_SIZE must be rejected
        bau.handle_memory_ext_write(
            SRC_1102,
            u32::try_from(MAX_MEMORY_SIZE).unwrap_or(u32::MAX),
            &[0xFF],
        );
        assert!(bau.memory_area.is_empty());
    }

    #[test]
    fn add_object_overflow() {
        let mut bau = handler_test_bau();
        // BAU starts with 4 objects; fill up to 256
        while bau.objects.len() < 256 {
            let obj = InterfaceObject::new(crate::interface_object::ObjectType::Device);
            assert!(bau.add_object(obj).is_some());
        }
        // 257th must fail
        let obj = InterfaceObject::new(crate::interface_object::ObjectType::Device);
        assert!(bau.add_object(obj).is_none());
    }

    #[test]
    fn handle_group_value_response_checks_update_enable() {
        let mut bau = test_bau();
        // Load GO table: 2 GOs, GO1 has update_enable (A-flag) + comm_enable (K-flag)
        let go1: u16 = (1 << 15) | (1 << 10) | 1; // A + K + size=1
        let go2: u16 = (1 << 10) | 1; // K only (no A-flag)
        let mut tbl = Vec::new();
        tbl.extend_from_slice(&2u16.to_be_bytes());
        tbl.extend_from_slice(&go1.to_be_bytes());
        tbl.extend_from_slice(&go2.to_be_bytes());
        bau.group_object_table.load(&tbl);

        // GroupValueResponse to GA 0x0801 (tsap=1 → asap=1): APDU 0x00,0x41 = response with data=1
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xBC, 0xE0, 0x11, 0x02, 0x08, 0x01, 0x01, 0x00, 0x41,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Updated
        );
        assert_eq!(bau.group_objects().get(1).unwrap().value_ref(), &[0x01]);

        // GroupValueResponse to GA 0x0802 (tsap=2 → asap=2): GO2 has no A-flag → should NOT update
        let frame2 = CemiFrame::parse(&[
            0x29, 0x00, 0xBC, 0xE0, 0x11, 0x02, 0x08, 0x02, 0x01, 0x00, 0x41,
        ])
        .unwrap();
        bau.process_frame(&frame2, 0);
        assert_eq!(
            bau.group_objects().get(2).unwrap().comm_flag(),
            ComFlag::Uninitialized
        );
    }

    #[test]
    fn handle_property_description_read_known_property() {
        let mut bau = test_bau();
        // Object 0 (device) has PID_OBJECT_TYPE (1) — read its description
        bau.handle_property_description_read(SRC_1102, 0, 1, 0);
        let resp = bau.next_outgoing_frame().expect("expected response");
        assert_eq!(resp.destination_address_raw(), 0x1102);
        // Payload should contain property_id=1 (not 0, which signals error)
        let payload = resp.payload();
        // PropertyDescriptionResponse APDU: [apci_hi, apci_lo, obj_idx, pid, pidx, ...]
        assert_ne!(payload[3], 0, "property_id=0 means error");
    }

    #[test]
    fn tp_descriptor_matches_pid_83() {
        let profile = knx_rs_core::knxip::DeviceProfile::TP;
        let device = device_object::new_device_object_with_profile([0; 6], [0; 6], profile);
        let mut bau = Bau::new(device, 1, 1);
        let mut pid = Vec::new();
        assert_eq!(
            bau.device()
                .read_property(PropertyId::DeviceDescriptor, 1, 1, &mut pid),
            1
        );
        assert_eq!(pid, [7, 0xb0]);
        bau.queue_device_descriptor_response(SRC_1102);
        assert!(bau.next_outgoing_frame().unwrap().payload().ends_with(&pid));
    }

    #[test]
    fn ets_reserves_unfilled_tables_before_writes_and_reuses_ap1() {
        let mut bau = test_bau();
        let mut allocate = |object, size| {
            for event in [&[4][..], &[1], &[3, 11, 0, 0, 0, size, 0, 0], &[2]] {
                bau.handle_property_write(
                    SRC_1102,
                    object,
                    PropertyId::LoadStateControl as u8,
                    1,
                    1,
                    event,
                );
            }
            bau.table_object(object).unwrap().table_reference()
        };
        assert_eq!(allocate(OBJ_APP_PROGRAM, 16), 0);
        assert_eq!(allocate(OBJ_ADDR_TABLE, 6), 16);
        assert_eq!(allocate(OBJ_ASSOC_TABLE, 10), 22);
        assert_eq!(allocate(OBJ_APP_PROGRAM, 16), 0);
        assert_eq!(bau.memory_area().len(), 32);
    }

    #[test]
    fn handle_property_description_read_unknown_object() {
        let mut bau = test_bau();
        // Object index 99 doesn't exist
        bau.handle_property_description_read(SRC_1102, 99, 1, 0);
        let resp = bau.next_outgoing_frame().expect("expected error response");
        assert_eq!(resp.destination_address_raw(), 0x1102);
        let payload = resp.payload();
        assert_eq!(&payload[2..], &[99, 1, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn handle_memory_ext_read_roundtrip() {
        let mut bau = test_bau();
        let data = [0xDE, 0xAD, 0xBE, 0xEF];
        bau.handle_memory_ext_write(SRC_1102, 0x0010, &data);
        // Drain the write response
        bau.next_outgoing_frame().unwrap();

        bau.handle_memory_ext_read(SRC_1102, 4, 0x0010);
        let resp = bau
            .next_outgoing_frame()
            .expect("expected ext read response");
        let payload = resp.payload();
        // MemoryExtReadResponse: [apci_hi, apci_lo, return_code, addr(3 bytes), data...]
        assert_eq!(payload[2], 0, "return_code should be 0 (success)");
        assert_eq!(&payload[6..10], &data);
    }

    #[test]
    fn memory_ext_read_out_of_range_returns_address_void() {
        let mut bau = test_bau();
        // No memory allocated → any read is out of range.
        bau.handle_memory_ext_read(SRC_1102, 4, 0x00_1000);
        let resp = bau.next_outgoing_frame().expect("ext read response");
        // Out-of-range must be ReturnCodes::AddressVoid (0xFD), not 0x01
        // (SuccessWithCrc). p[2] is the return code.
        assert_eq!(resp.payload()[2], 0xFD);
    }

    #[test]
    fn ext_property_write_return_codes_distinguish_readonly_from_missing() {
        let mut bau = test_bau();
        let params = |ot: u16, pid: u16| ExtPropertyParams {
            object_type: ot,
            object_instance: 1,
            property_id: pid,
            count: 1,
            start_index: 1,
        };

        // Nonexistent object type → AddressVoid.
        assert_eq!(
            bau.apply_ext_property_write(&params(0x0099, 1), &[0]),
            RETURN_CODE_ADDRESS_VOID
        );
        // Device object exists, but ProgramVersion is not one of its properties → AddressVoid.
        assert_eq!(
            bau.apply_ext_property_write(&params(0, PropertyId::ProgramVersion as u16), &[0u8; 5]),
            RETURN_CODE_ADDRESS_VOID
        );
        // ManufacturerId exists on the device object but is read-only → AccessReadOnly
        // (NOT AddressVoid — the resource is present).
        assert_eq!(
            bau.apply_ext_property_write(&params(0, PropertyId::ManufacturerId as u16), &[0u8; 2]),
            RETURN_CODE_ACCESS_READ_ONLY
        );
        // Writable ProgramVersion on the application program (OT3) → Success.
        assert_eq!(
            bau.apply_ext_property_write(
                &params(3, PropertyId::ProgramVersion as u16),
                &[1, 2, 3, 4, 5]
            ),
            RETURN_CODE_SUCCESS
        );
    }

    #[test]
    fn property_value_ext_write_con_response_carries_return_code() {
        use knx_rs_core::message::ApduType;
        let mut bau = test_bau();

        // Write ProgramVersion (5 bytes) to the application program (OT3) via the
        // extended, confirmed service. object_type=3, instance=1, pid=0x0D
        // (ProgramVersion), count=1, start_index=1, then 5 data bytes.
        // Ext header: ot(2)=0x0003, oi_hi(1)=0x00, oi_lo|pid_hi(1)=0x10, pid_lo(1)=0x0D,
        // count(1)=0x01, start_index(2)=0x0001, data(5).
        let apdu = &[
            0x01, 0xCE, // A_PropertyValueExtWriteCon (0x1CE)
            0x00, 0x03, 0x00, 0x10, 0x0D, 0x01, 0x00,
            0x01, // ot=3, oi=1, pid=0x0D, count=1, si=1
            0x11, 0x22, 0x33, 0x44, 0x55, // program version (5-byte element)
        ];
        let frame = CemiFrame::new_l_data(
            MessageCode::LDataInd,
            SRC_1102,
            DestinationAddress::Individual(IndividualAddress::from_raw(0x1101)),
            Priority::System,
            apdu,
        );
        bau.process_frame(&frame, 0);

        let resp = bau.next_outgoing_frame().expect("write-con response");
        let apdu = resp.tpdu().and_then(|t| match t {
            Tpdu::Data { apdu, .. } => Some(apdu),
            Tpdu::Control { .. } => None,
        });
        let apdu = apdu.expect("data tpdu");
        // Must be a PropertyValueExtWriteConResponse (0x1CF), not the plain
        // PropertyValueExtResponse (0x1CD).
        assert_eq!(apdu.apdu_type, ApduType::PropertyValueExtWriteConResponse);
        // Its trailing byte is the return code — 0x00 (Success) for a real property.
        assert_eq!(*apdu.data.last().unwrap(), RETURN_CODE_SUCCESS);
    }

    #[test]
    fn handle_memory_ext_write_roundtrip() {
        let mut bau = test_bau();
        bau.handle_memory_ext_write(SRC_1102, 0x0020, &[0xCA, 0xFE]);
        assert_eq!(bau.memory_area[0x20], 0xCA);
        assert_eq!(bau.memory_area[0x21], 0xFE);
    }

    #[test]
    fn system_network_parameter_read_gated_on_prog_mode_and_operand() {
        let mut bau = test_bau();
        // test_info = [reserved, operand, ..]; operand 0x01 = serial-by-prog-mode.
        let progmode = [0x00, NM_READ_SERIAL_BY_PROG_MODE];
        let other = [0x00, 0x02]; // NM_Read_SerialNumber_By_ExFactoryState

        // Right operand but NOT in prog mode → no reply.
        bau.handle_system_network_parameter_read(OBJECT_TYPE_DEVICE, PID_SERIAL_NUMBER, &progmode);
        assert!(
            bau.next_outgoing_frame().is_none(),
            "no reply outside programming mode"
        );

        device_object::set_prog_mode(bau.device_mut(), true);

        // Wrong operand in prog mode → no reply.
        bau.handle_system_network_parameter_read(OBJECT_TYPE_DEVICE, PID_SERIAL_NUMBER, &other);
        assert!(
            bau.next_outgoing_frame().is_none(),
            "no reply for a non-programming-mode operand"
        );

        // Right operand + prog mode → a broadcast reply carrying the serial.
        bau.handle_system_network_parameter_read(OBJECT_TYPE_DEVICE, PID_SERIAL_NUMBER, &progmode);
        let resp = bau.next_outgoing_frame().expect("serial reply");
        assert_eq!(resp.destination_address_raw(), 0, "reply is a broadcast");
    }

    #[test]
    fn init_read_requests_queues_for_i_flag() {
        let mut bau = test_bau();
        // Load GO table: GO1 has I-flag (read_on_init) + K-flag (comm_enable)
        let go1: u16 = (1 << 13) | (1 << 10) | 1; // I + K + size=1
        let go2: u16 = (1 << 10) | 1; // K only (no I-flag)
        let mut tbl = Vec::new();
        tbl.extend_from_slice(&2u16.to_be_bytes());
        tbl.extend_from_slice(&go1.to_be_bytes());
        tbl.extend_from_slice(&go2.to_be_bytes());
        bau.group_object_table.load(&tbl);

        bau.init_read_requests();

        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::ReadRequest
        );
        // GO2 has no I-flag → should remain Uninitialized
        assert_eq!(
            bau.group_objects().get(2).unwrap().comm_flag(),
            ComFlag::Uninitialized
        );
    }

    #[test]
    fn save_restore_full_roundtrip() {
        let mut bau = test_bau();

        // Set up loaded tables with memory data
        bau.addr_table_object.handle_load_event(&[1], 0);
        let alc = [0x03, 0x0B, 0x00, 0x00, 0x00, 0x06, 0x01, 0x00];
        bau.addr_table_object.handle_load_event(&alc, 0);
        bau.handle_memory_write(0x0000, &[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]);
        bau.addr_table_object.handle_load_event(&[2], 6);
        let tbl_data = bau.addr_table_object.data(&bau.memory_area).to_vec();
        bau.address_table.load(&tbl_data);

        bau.assoc_table_object.handle_load_event(&[1], 0);
        let alc2 = [0x03, 0x0B, 0x00, 0x00, 0x00, 0x0A, 0x01, 0x06];
        bau.assoc_table_object.handle_load_event(&alc2, 0);
        bau.handle_memory_write(
            0x0006,
            &[0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02],
        );
        bau.assoc_table_object.handle_load_event(&[2], 16);
        let tbl_data2 = bau.assoc_table_object.data(&bau.memory_area).to_vec();
        bau.association_table.load(&tbl_data2);

        // Application program must load too (persisted via its table-object state).
        bau.app_program_object.handle_load_event(&[1], 0);
        bau.app_program_object.handle_load_event(&[2], 16);

        // Write some extra memory
        bau.handle_memory_write(0x0010, &[0xCA, 0xFE]);

        // Verify pre-save state
        assert!(bau.configured());
        assert_eq!(bau.address_table.get_tsap(0x0801), Some(1));

        let saved = bau.save();

        // Restore into fresh BAU
        let mut bau2 = test_bau();
        assert!(!bau2.configured());
        bau2.restore(&saved).unwrap();

        assert!(bau2.configured());
        assert_eq!(bau2.address_table.get_tsap(0x0801), Some(1));
        assert_eq!(bau2.address_table.get_tsap(0x0802), Some(2));
        assert_eq!(bau2.memory_area[0x10], 0xCA);
        assert_eq!(bau2.memory_area[0x11], 0xFE);
    }

    #[test]
    fn authorize_request_responds_with_level() {
        let mut bau = test_bau();
        // Build AuthorizeRequest APDU: APCI 0x3D1, data=[reserved, key(4)]
        let apdu_payload = &[0x03, 0xD1, 0x00, 0x00, 0x00, 0x00, 0x00];
        let src = IndividualAddress::from_raw(0x1102);
        let dst = DestinationAddress::Individual(IndividualAddress::from_raw(0x1101));
        let frame = CemiFrame::new_l_data(
            MessageCode::LDataInd,
            src,
            dst,
            Priority::System,
            apdu_payload,
        );
        bau.process_frame(&frame, 0);
        let resp = bau
            .next_outgoing_frame()
            .expect("expected AuthorizeResponse");
        assert_eq!(resp.destination_address_raw(), 0x1102);
        // AuthorizeResponse APCI = 0x3D2, payload[2] = level
        let p = resp.payload();
        assert_eq!(p[0] & 0x03, 0x03);
        assert_eq!(p[1], 0xD2);
        assert_eq!(p[2], 0); // AUTH_LEVEL_FULL
    }

    #[test]
    fn key_write_responds_with_level() {
        let mut bau = test_bau();
        // KeyWrite APCI 0x3D3, data=[level, key(4)]
        let apdu_payload = &[0x03, 0xD3, 0x02, 0x00, 0x00, 0x00, 0xFF];
        let src = IndividualAddress::from_raw(0x1102);
        let dst = DestinationAddress::Individual(IndividualAddress::from_raw(0x1101));
        let frame = CemiFrame::new_l_data(
            MessageCode::LDataInd,
            src,
            dst,
            Priority::System,
            apdu_payload,
        );
        bau.process_frame(&frame, 0);
        let resp = bau.next_outgoing_frame().expect("expected KeyResponse");
        assert_eq!(resp.destination_address_raw(), 0x1102);
        let p = resp.payload();
        assert_eq!(p[0] & 0x03, 0x03);
        assert_eq!(p[1], 0xD4); // KeyResponse APCI low
        assert_eq!(p[2], 0x02); // echoed level
    }

    #[test]
    fn function_property_command_responds() {
        let mut bau = test_bau();
        // FunctionPropertyCommand APCI 0x2C7, data=[obj_idx, pid, ...]
        let apdu_payload = &[0x02, 0xC7, 0x00, 0x01];
        let src = IndividualAddress::from_raw(0x1102);
        let dst = DestinationAddress::Individual(IndividualAddress::from_raw(0x1101));
        let frame = CemiFrame::new_l_data(
            MessageCode::LDataInd,
            src,
            dst,
            Priority::System,
            apdu_payload,
        );
        bau.process_frame(&frame, 0);
        let resp = bau
            .next_outgoing_frame()
            .expect("expected FunctionPropertyStateResponse");
        assert_eq!(resp.destination_address_raw(), 0x1102);
        let p = resp.payload();
        assert_eq!(p[0] & 0x03, 0x02);
        assert_eq!(p[1], 0xC9); // FunctionPropertyStateResponse APCI low
        assert_eq!(p[2], 0x00); // object_index
        assert_eq!(p[3], 0x01); // property_id
    }

    #[test]
    fn adc_read_responds_with_zero() {
        let mut bau = test_bau();
        // AdcRead APCI 0x180 (short APCI, but needs long encoding for channel+count)
        let apdu_payload = &[0x01, 0x80, 0x03, 0x01]; // APCI=0x180, channel=3, count=1
        let src = IndividualAddress::from_raw(0x1102);
        let dst = DestinationAddress::Individual(IndividualAddress::from_raw(0x1101));
        let frame = CemiFrame::new_l_data(
            MessageCode::LDataInd,
            src,
            dst,
            Priority::System,
            apdu_payload,
        );
        bau.process_frame(&frame, 0);
        let resp = bau.next_outgoing_frame().expect("expected AdcResponse");
        assert_eq!(resp.destination_address_raw(), 0x1102);
        let p = resp.payload();
        // AdcResponse APCI 0x1C0, value should be 0
        assert_eq!(p[0] & 0x03, 0x01);
        assert_eq!(p[1] & 0xC0, 0xC0); // AdcResponse APCI low high bits
        assert_eq!(
            p[2], 0x00,
            "read-count byte is hardcoded 0 (no ADC hardware)"
        );
        assert_eq!(p[3], 0x00); // value high
        assert_eq!(p[4], 0x00); // value low
    }

    #[test]
    fn poll_processes_read_requests() {
        let mut bau = test_bau();
        // Mark tables as loaded
        mark_configured(&mut bau);

        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .request_object_read();
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::ReadRequest
        );

        bau.poll(0);
        let frame = bau.next_outgoing_frame().expect("expected GroupValueRead");
        assert_eq!(frame.destination_address_raw(), 0x0801);
        // GroupValueRead APCI = 0x000
        let p = frame.payload();
        assert_eq!(p[0], 0x00);
        assert_eq!(p[1], 0x00);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Transmitting
        );
    }

    #[test]
    fn load_tables_from_memory_loads_addr_and_assoc() {
        let mut bau = test_bau();
        // Clear pre-loaded tables
        bau.address_table = AddressTable::new();
        bau.association_table = AssociationTable::new();
        assert_eq!(bau.address_table.entry_count(), 0);
        assert_eq!(bau.association_table.entry_count(), 0);

        // Set up memory: addr table at offset 0 (6 bytes), assoc table at offset 6 (10 bytes)
        let mut mem = Vec::new();
        mem.extend_from_slice(&[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]); // addr: 2 entries
        mem.extend_from_slice(&[0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02]); // assoc: 2 entries
        bau.set_memory_area(mem);

        bau.load_tables_from_memory(0, 6, 6, 10);

        assert_eq!(bau.address_table.entry_count(), 2);
        assert_eq!(bau.address_table.get_tsap(0x0801), Some(1));
        assert_eq!(bau.address_table.get_tsap(0x0802), Some(2));
        assert_eq!(bau.association_table.entry_count(), 2);
        assert_eq!(bau.association_table.translate_asap(1), Some(1));
        assert_eq!(bau.association_table.translate_asap(2), Some(2));
    }

    #[test]
    fn load_group_object_table_reinitializes_gos() {
        let mut bau = test_bau();
        // All GOs start with size 1
        assert_eq!(bau.group_objects().get(1).unwrap().value_size(), 1);

        // Load GO table: GO1=value_type 8 (2 bytes), GO2=value_type 14 (14 bytes)
        let go1: u16 = (1 << 10) | 8;
        let go2: u16 = (1 << 10) | 0x000E;
        let mut tbl = Vec::new();
        tbl.extend_from_slice(&2u16.to_be_bytes());
        tbl.extend_from_slice(&go1.to_be_bytes());
        tbl.extend_from_slice(&go2.to_be_bytes());
        bau.load_group_object_table(&tbl);

        assert_eq!(bau.group_objects().get(1).unwrap().value_size(), 2);
        assert_eq!(bau.group_objects().get(2).unwrap().value_size(), 14);
    }

    #[test]
    fn uninitialized_go_does_not_respond_to_read() {
        let mut bau = test_bau();
        // Load GO table with read_enable + comm_enable
        let go1: u16 = (1 << 11) | (1 << 10) | 7; // L + K + value_type=7
        let mut tbl = Vec::new();
        tbl.extend_from_slice(&2u16.to_be_bytes());
        tbl.extend_from_slice(&go1.to_be_bytes());
        tbl.extend_from_slice(&go1.to_be_bytes());
        bau.load_group_object_table(&tbl);

        // GO1 is uninitialized — GroupValueRead should NOT produce a response
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xBC, 0xE0, 0x11, 0x02, 0x08, 0x01, 0x01, 0x00, 0x00,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        assert!(bau.next_outgoing_frame().is_none());

        // Initialize GO1, then read should produce a response
        bau.group_objects
            .get_mut(1)
            .unwrap()
            .write_value_no_send(&[42]);
        bau.process_frame(&frame, 0);
        assert!(bau.next_outgoing_frame().is_some());
    }

    #[test]
    fn property_ext_description_read_responds() {
        let mut bau = test_bau();
        device_object::set_individual_address(bau.device_mut(), 0x1101);

        // Request description of ObjectType property (PID 1) on device object (type 0, instance 0)
        bau.handle_property_ext_description_read(SRC_1102, 0, 0, 1, 0, 0);

        let frame = bau.next_outgoing_frame();
        assert!(frame.is_some(), "should send ext description response");
    }

    #[test]
    fn property_ext_description_read_unsupported_type_ignored() {
        let mut bau = test_bau();
        device_object::set_individual_address(bau.device_mut(), 0x1101);

        // descriptionType != 0 should be silently ignored
        bau.handle_property_ext_description_read(SRC_1102, 0, 0, 1, 1, 0);

        assert!(
            bau.next_outgoing_frame().is_none(),
            "unsupported descriptionType should not respond"
        );
    }

    #[test]
    fn memory_write_zero_length() {
        let mut bau = handler_test_bau();
        bau.handle_memory_write(0x0010, &[0xAA]);
        let before = bau.memory_area.clone();
        // Write empty data — should not crash and memory should be unchanged
        bau.handle_memory_write(0x0010, &[]);
        assert_eq!(
            bau.memory_area, before,
            "empty write should not modify memory"
        );
    }

    #[test]
    fn memory_write_at_exact_max_boundary() {
        let mut bau = handler_test_bau();
        // handle_memory_write uses u16 address, max addressable is 0xFFFF
        // Write 4 bytes ending exactly at 0xFFFF+4 = 0x10003 (within MAX_MEMORY_SIZE)
        let addr: u16 = 0xFFFC;
        let data = [0xDE, 0xAD, 0xBE, 0xEF];
        bau.handle_memory_write(addr, &data);
        assert_eq!(
            bau.memory_area.len(),
            0x10000,
            "memory should grow to addr + data.len()"
        );
        assert_eq!(
            &bau.memory_area[addr as usize..],
            &data,
            "data at boundary should be written correctly"
        );
    }

    #[test]
    fn memory_read_zero_count() {
        let mut bau = handler_test_bau();
        bau.handle_memory_write(0x0000, &[0xAA, 0xBB]);
        // Read with count=0
        bau.handle_memory_read(SRC_1102, 0, 0x0000);
        let resp = bau.next_outgoing_frame().expect("expected memory response");
        let payload = resp.payload();
        // count nibble should be 0 and no data bytes
        assert_eq!(payload[1] & 0x0F, 0, "count should be 0");
        assert_eq!(payload.len(), 4, "response should have no data bytes");
    }

    #[test]
    fn full_ets_download_flow() {
        let mut bau = test_bau();
        // Clear pre-loaded tables
        bau.address_table = AddressTable::new();
        bau.association_table = AssociationTable::new();
        assert!(!bau.configured());

        // 1. Address table: StartLoading
        bau.addr_table_object.handle_load_event(&[1], 0);
        // 2. ALC: allocate 6 bytes at current memory_area_len (0)
        let alc = [0x03, 0x0B, 0x00, 0x00, 0x00, 0x06, 0x01, 0x00];
        bau.addr_table_object
            .handle_load_event(&alc, bau.memory_area.len());
        // 3. MemoryWrite: addr table data (2 entries: 0x0801, 0x0802)
        bau.handle_memory_write(0x0000, &[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]);
        // 4. LoadCompleted
        let (became_loaded, _) = bau.addr_table_object.handle_load_event(&[2], 6);
        assert!(became_loaded);
        let tbl = bau.addr_table_object.data(&bau.memory_area).to_vec();
        bau.address_table.load(&tbl);
        assert_eq!(bau.address_table.get_tsap(0x0801), Some(1));

        // Repeat for association table
        bau.assoc_table_object.handle_load_event(&[1], 0);
        let alc2 = [0x03, 0x0B, 0x00, 0x00, 0x00, 0x0A, 0x01, 0x06];
        bau.assoc_table_object
            .handle_load_event(&alc2, bau.memory_area.len());
        bau.handle_memory_write(
            0x0006,
            &[0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02],
        );
        let (became_loaded, _) = bau.assoc_table_object.handle_load_event(&[2], 16);
        assert!(became_loaded);
        let tbl2 = bau.assoc_table_object.data(&bau.memory_area).to_vec();
        bau.association_table.load(&tbl2);

        // Application program (object 4) must also load before the device activates.
        assert!(!bau.configured(), "app program still unloaded");
        bau.app_program_object.handle_load_event(&[1], 0);
        bau.app_program_object.handle_load_event(&[2], 16);

        assert!(bau.configured());
        assert_eq!(bau.association_table.translate_asap(1), Some(1));
    }

    // ── Frame-driven System-B download harness ───────────────────────────────
    //
    // Unlike `full_ets_download_flow` (which calls the load/memory handlers
    // directly), these reconstruct the exact cEMI frames ETS puts on the bus and
    // drive them through the public `process_frame` entry point. That routes
    // every APDU through `CemiFrame::parse` → `Apdu::parse` (`decode_apci`) →
    // `parse_indication` → dispatch — the same wire path the live stack runs.
    // `decode_apci` is where a basic-memory APDU's 6-bit count and its
    // address/data used to be shifted by one byte; a download driven through
    // frames (rather than direct calls) is the only thing that pins that decode.

    /// Build a connectionless (`T_Data_Individual`) `L_Data.ind` cEMI frame
    /// carrying `apdu` (bytes starting at the APCI header). The NPDU length octet
    /// is `apdu.len() - 1`, per the cEMI convention (the TPCI octet is excluded).
    fn ind_frame(src: u16, dst: u16, apdu: &[u8]) -> Vec<u8> {
        let mut f = vec![
            0x29,
            0x00,
            0xB0,
            0x60,
            (src >> 8) as u8,
            (src & 0xFF) as u8,
            (dst >> 8) as u8,
            (dst & 0xFF) as u8,
            u8::try_from(apdu.len() - 1).unwrap(),
        ];
        f.extend_from_slice(apdu);
        f
    }

    /// Build a broadcast `L_Data.ind` frame (group addressing, destination 0).
    fn bcast_frame(src: u16, apdu: &[u8]) -> Vec<u8> {
        let mut f = vec![
            0x29,
            0x00,
            0xB0,
            0xE0, // group addressing
            (src >> 8) as u8,
            (src & 0xFF) as u8,
            0x00,
            0x00, // broadcast address
            u8::try_from(apdu.len() - 1).unwrap(),
        ];
        f.extend_from_slice(apdu);
        f
    }

    /// APCI header `[hi, lo]` for a service: `hi` is the two APCI bits that share
    /// byte 0 with the TPCI, `lo` is the low 8 APCI bits.
    fn apci_hdr(t: knx_rs_core::message::ApduType) -> [u8; 2] {
        let b = (t as u16).to_be_bytes();
        [b[0] & 0x03, b[1]]
    }

    /// `A_PropertyValue_Write` APDU (long form): object / PID / count / start
    /// index, followed by the element data.
    fn prop_write_apdu(obj: u8, pid: u8, count: u8, start: u16, data: &[u8]) -> Vec<u8> {
        let [hi, lo] = apci_hdr(knx_rs_core::message::ApduType::PropertyValueWrite);
        let mut a = vec![
            hi,
            lo,
            obj,
            pid,
            (count << 4) | ((start >> 8) as u8 & 0x0F),
            (start & 0xFF) as u8,
        ];
        a.extend_from_slice(data);
        a
    }

    /// `A_Memory_Write` APDU — the byte count packs into byte 1's low 6 bits,
    /// then the 2-byte address and the payload. This is the frame whose decode
    /// the fix repaired (byte 1 must survive into the parser at `data[0]`).
    fn mem_write_apdu(count: u8, address: u16, data: &[u8]) -> Vec<u8> {
        let [hi, lo] = apci_hdr(knx_rs_core::message::ApduType::MemoryWrite);
        let mut a = vec![
            hi,
            lo | (count & 0x3F),
            (address >> 8) as u8,
            (address & 0xFF) as u8,
        ];
        a.extend_from_slice(data);
        a
    }

    #[test]
    fn dual_program_commissioning_is_explicit_and_persistent() {
        let dual = || {
            let mut bau =
                Bau::new_dual_program(device_object::new_device_object([0; 6], [0; 6]), 1, 1);
            device_object::set_individual_address(bau.device_mut(), 0x1101);
            bau
        };
        let mut bau = dual();
        let mut list = Vec::new();
        assert_eq!(
            bau.device()
                .read_property(PropertyId::IoList, 1, 6, &mut list),
            6
        );
        assert_eq!(list, [0, 0, 0, 1, 0, 2, 0, 9, 0, 3, 0, 3]);
        mark_configured(&mut bau);
        assert!(!bau.configured());
        let write = |b: &mut Bau, obj, pid, bytes: &[u8]| {
            let payload = prop_write_apdu(obj, pid, 1, 1, bytes);
            b.process_frame(
                &CemiFrame::parse(&ind_frame(0xffb1, 0x1101, &payload)).unwrap(),
                0,
            );
        };
        for id in [4, 5] {
            write(&mut bau, id, 5, &[4]);
            write(&mut bau, id, 5, &[1]);
            write(&mut bau, id, 5, &[3, 11, 0, 0, 0, 2, 1, id]);
            write(&mut bau, id, 13, &[id; 5]);
            write(&mut bau, id, 5, &[2]);
        }
        assert!(bau.configured());
        let saved = bau.save();
        let mut restored = dual();
        restored.restore(&saved).unwrap();
        assert_eq!(restored.save(), saved);
        assert!(restored.configured());
        for id in [4, 5] {
            let mut version = Vec::new();
            restored.object(id).unwrap().read_property(
                PropertyId::ProgramVersion,
                1,
                1,
                &mut version,
            );
            assert_eq!(version, [id; 5]);
            assert_eq!(
                restored
                    .table_object(id)
                    .unwrap()
                    .data(restored.memory_area()),
                [id; 2]
            );
        }
        write(&mut restored, 5, 5, &[4]);
        assert!(!restored.configured());
        assert_eq!(
            restored.table_object(4).unwrap().load_state(),
            LoadState::Loaded
        );
        restored.restore(&saved).unwrap();
        restored.apply_master_reset(ERASE_FACTORY_RESET);
        assert_eq!(
            restored.table_object(5).unwrap().load_state(),
            LoadState::Unloaded
        );
        assert!(test_bau().restore(&saved).is_err());
        assert!(dual().restore(&test_bau().save()).is_err());
        for len in 0..saved.len() {
            assert!(dual().restore(&saved[..len]).is_err());
        }
    }

    #[test]
    fn frame_driven_system_b_download_configures_device() {
        const ETS: u16 = 0xFFB1; // 15.15.177 — a typical ETS management address
        const DEV: u16 = 0x1101; // the device's own individual address (test_bau)
        const LSC: u8 = PropertyId::LoadStateControl as u8;

        let mut bau = test_bau();
        // Start from a blank device — nothing pre-loaded.
        bau.address_table = AddressTable::new();
        bau.association_table = AssociationTable::new();
        assert!(!bau.configured(), "precondition: unconfigured");

        let send = |bau: &mut Bau, apdu: &[u8]| {
            let frame = CemiFrame::parse(&ind_frame(ETS, DEV, apdu)).unwrap();
            bau.process_frame(&frame, 0);
        };

        // ── Address table (object 1) ──
        send(&mut bau, &prop_write_apdu(OBJ_ADDR_TABLE, LSC, 1, 1, &[1])); // StartLoading
        send(
            &mut bau,
            &prop_write_apdu(
                OBJ_ADDR_TABLE,
                LSC,
                1,
                1,
                &[0x03, 0x0B, 0x00, 0x00, 0x00, 0x06, 0x01, 0x00],
            ),
        ); // AdditionalLoadControls: relative allocation of 6 bytes
        send(
            &mut bau,
            &mem_write_apdu(6, 0x0000, &[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]),
        ); // 2 group addresses → the frame the decode fix repaired
        send(&mut bau, &prop_write_apdu(OBJ_ADDR_TABLE, LSC, 1, 1, &[2])); // LoadCompleted

        // Proof the memory write landed at the right offset with the right bytes:
        // the address table now translates the downloaded group addresses.
        assert_eq!(bau.address_table.get_tsap(0x0801), Some(1));
        assert_eq!(bau.address_table.get_tsap(0x0802), Some(2));
        assert_eq!(
            &bau.memory_area[0..6],
            &[0x00, 0x02, 0x08, 0x01, 0x08, 0x02]
        );

        // ── Association table (object 2) ──
        send(&mut bau, &prop_write_apdu(OBJ_ASSOC_TABLE, LSC, 1, 1, &[1]));
        send(
            &mut bau,
            &prop_write_apdu(
                OBJ_ASSOC_TABLE,
                LSC,
                1,
                1,
                &[0x03, 0x0B, 0x00, 0x00, 0x00, 0x0A, 0x01, 0x06],
            ),
        );
        send(
            &mut bau,
            &mem_write_apdu(
                10,
                0x0006,
                &[0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02],
            ),
        );
        send(&mut bau, &prop_write_apdu(OBJ_ASSOC_TABLE, LSC, 1, 1, &[2]));

        // Not configured yet — the application program (object 4) is still Unloaded.
        assert!(
            !bau.configured(),
            "must not be configured until the application program is loaded"
        );

        // ── Application program (object 4) ── the snapdog .knxprod ObjIdx=4 step.
        send(&mut bau, &prop_write_apdu(OBJ_APP_PROGRAM, LSC, 1, 1, &[1]));
        send(
            &mut bau,
            &prop_write_apdu(
                OBJ_APP_PROGRAM,
                LSC,
                1,
                1,
                &[0x03, 0x0B, 0x00, 0x00, 0x00, 0x04, 0x01, 0x10],
            ),
        );
        send(
            &mut bau,
            &mem_write_apdu(4, 0x0010, &[0xDE, 0xAD, 0xBE, 0xEF]),
        );
        send(&mut bau, &prop_write_apdu(OBJ_APP_PROGRAM, LSC, 1, 1, &[2]));

        assert!(
            bau.configured(),
            "device must be configured after a full frame-driven download"
        );
        assert_eq!(bau.association_table.translate_asap(1), Some(1));
        assert_eq!(
            &bau.memory_area[6..16],
            &[0x00, 0x02, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02]
        );
        assert_eq!(&bau.memory_area[16..20], &[0xDE, 0xAD, 0xBE, 0xEF]);
    }

    #[test]
    fn configured_requires_app_program_loaded() {
        // System B activation gate: a device with address + association tables
        // loaded but the application program still Unloaded is NOT activated and
        // must not participate in group communication (mirrors C++ configured()).
        let mut bau = test_bau();
        bau.addr_table_object.handle_load_event(&[1], 0);
        bau.addr_table_object.handle_load_event(&[2], 0);
        bau.assoc_table_object.handle_load_event(&[1], 0);
        bau.assoc_table_object.handle_load_event(&[2], 0);

        assert!(
            !bau.configured(),
            "addr+assoc loaded but app program Unloaded must NOT be configured"
        );
        // Group communication must not flow while unconfigured.
        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .write_value(&[1]);
        bau.poll(0);
        assert!(
            bau.next_outgoing_frame().is_none(),
            "no group traffic before activation"
        );

        // Loading the application program activates the device.
        bau.app_program_object.handle_load_event(&[1], 0);
        bau.app_program_object.handle_load_event(&[2], 0);
        assert!(
            bau.configured(),
            "configured once the application program reaches Loaded"
        );
        bau.poll(0);
        assert!(
            bau.next_outgoing_frame().is_some(),
            "group traffic flows after activation"
        );
    }

    #[test]
    fn transmit_confirmation_clears_transmitting_state() {
        let mut bau = test_bau();
        mark_configured(&mut bau);

        // Write GO 1 and poll → it sends to GA 0x0801 and enters Transmitting.
        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .write_value(&[1]);
        bau.poll(0);
        let frame = bau.next_outgoing_frame().expect("group write frame");
        assert_eq!(frame.destination_address_raw(), 0x0801);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Transmitting
        );

        // A positive L_Data.con (MC 0x2E, ctrl1 bit0=0) for GA 0x0801 → Ok.
        let con_ok = CemiFrame::parse(&[
            0x2E, 0x00, 0xBC, 0xE0, 0x11, 0x01, 0x08, 0x01, 0x01, 0x00, 0x80,
        ])
        .unwrap();
        bau.process_frame(&con_ok, 0);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Ok,
            "positive .con must advance the object to Ok"
        );

        // Re-send, then a negative .con (ctrl1 bit0=1) marks it Error.
        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .write_value(&[1]);
        bau.poll(0);
        let _ = bau.next_outgoing_frame();
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Transmitting
        );
        let con_err = CemiFrame::parse(&[
            0x2E, 0x00, 0xBD, 0xE0, 0x11, 0x01, 0x08, 0x01, 0x01, 0x00, 0x80,
        ])
        .unwrap();
        bau.process_frame(&con_err, 0);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Error,
            "negative .con must mark the object Error"
        );
    }

    #[test]
    fn transmit_confirmation_not_dispatched_as_write() {
        // A .con echoes a frame WE sent; it must not be parsed as an incoming
        // GroupValueWrite that updates the object with our own payload.
        let mut bau = test_bau();
        mark_configured(&mut bau);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Uninitialized
        );

        let con = CemiFrame::parse(&[
            0x2E, 0x00, 0xBC, 0xE0, 0x11, 0x01, 0x08, 0x01, 0x02, 0x00, 0x80, 0xAA,
        ])
        .unwrap();
        bau.process_frame(&con, 0);

        assert_ne!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Updated,
            "a .con must not be dispatched as an incoming write"
        );
        assert_ne!(bau.group_objects().get(1).unwrap().value_ref(), &[0xAA]);
        assert!(
            bau.next_outgoing_frame().is_none(),
            "a .con must not produce a response"
        );
    }

    #[test]
    fn basic_restart_drops_connection_and_flags_host() {
        use knx_rs_core::message::{ApduType, TpduType};

        let mut bau = test_bau();
        // ETS opens a management connection.
        let connect = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x00, 0x80, 0x00,
        ])
        .unwrap();
        bau.process_frame(&connect, 0);
        assert_eq!(
            bau.transport.state(),
            crate::transport_layer::State::OpenIdle
        );
        while bau.next_outgoing_frame().is_some() {} // drain the connect ACK
        assert!(!bau.restart_requested());

        // Connected A_Restart (BasicRestart, APCI 0x380) at sequence 0.
        let restart = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x01, 0x43, 0x80,
        ])
        .unwrap();
        bau.process_frame(&restart, 0);

        // A basic restart emits NO A_Restart/RestartMasterReset response, and it
        // actively drops the connection with a T_Disconnect.
        let mut saw_disconnect = false;
        while let Some(f) = bau.next_outgoing_frame() {
            match f.tpdu() {
                Some(Tpdu::Control { tpdu_type, .. }) => {
                    if tpdu_type == TpduType::Disconnect {
                        saw_disconnect = true;
                    }
                }
                Some(Tpdu::Data { apdu, .. }) => assert!(
                    !matches!(
                        apdu.apdu_type,
                        ApduType::Restart | ApduType::RestartMasterReset
                    ),
                    "basic restart must emit no restart response"
                ),
                None => {}
            }
        }
        assert!(
            saw_disconnect,
            "basic restart must drop the open connection (T_Disconnect)"
        );
        assert_eq!(bau.transport.state(), crate::transport_layer::State::Closed);

        // The host learns a restart was requested exactly once, then it clears.
        assert!(bau.take_restart_pending());
        assert!(!bau.take_restart_pending());
    }

    /// Open a management connection from 1.1.2 and drain the connect ACK.
    fn open_connection(bau: &mut Bau) {
        let connect = CemiFrame::parse(&[
            0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x00, 0x80, 0x00,
        ])
        .unwrap();
        bau.process_frame(&connect, 0);
        while bau.next_outgoing_frame().is_some() {}
    }

    #[test]
    fn master_reset_in_wire_form_is_executed_and_answered() {
        // A_Restart, master reset: `03 81 <erase code> <channel>` as numbered
        // data (sequence 0) on an open connection, exactly as ETS sends it. The
        // second form repeats the low APCI octet in front of the erase code, as
        // callers did to get past the old parser; it must keep working.
        for repeated_apci in [false, true] {
            for (erase_code, expect_ok) in
                [(0x01_u8, true), (0x02, true), (0x07, true), (0x08, false)]
            {
                let mut bau = test_bau();
                open_connection(&mut bau);
                let mut frame = vec![0x29, 0x00, 0xB0, 0x60, 0x11, 0x02, 0x11, 0x01, 0x03, 0x43];
                frame.push(0x81);
                if repeated_apci {
                    frame[8] = 0x04;
                    frame.push(0x81);
                }
                frame.extend([erase_code, 0x00]);
                bau.process_frame(&CemiFrame::parse(&frame).unwrap(), 0);

                // The response carries the response bit in the low APCI octet
                // (0xA1), so it does not decode to a known `ApduType`; look at
                // the bytes.
                let mut response = None;
                while let Some(f) = bau.next_outgoing_frame() {
                    let p = f.payload();
                    if p.len() >= 5 && p[0] & 0x03 == 0x03 && p[1] == 0xA1 {
                        response = Some(p.to_vec());
                    }
                }
                let p = response.unwrap_or_else(|| {
                    panic!("erase code {erase_code:#04x}: no A_Restart response was queued")
                });
                assert_eq!(p[2], if expect_ok { 0x00 } else { 0x02 });
                assert_eq!(bau.take_restart_pending(), expect_ok);
            }
        }
    }

    #[test]
    fn system_b_object_layout_ot9_at_index_3_app_program_at_index_4() {
        // System B interface-object order: 0=Device,1=Addr,2=Assoc,3=OT9,4=App.
        let bau = test_bau();

        let mut ot = Vec::new();
        bau.object(OBJ_GROUP_OBJ_TABLE).unwrap().read_property(
            PropertyId::ObjectType,
            1,
            1,
            &mut ot,
        );
        assert_eq!(
            ot,
            &[0x00, 0x09],
            "index 3 must be the OT9 group object table"
        );
        // Its load-state machine is logically Loaded (the table is compiled in).
        assert_eq!(
            bau.group_object_table_object.load_state(),
            LoadState::Loaded,
            "logical-only GO table must report Loaded without a download"
        );
        // The LoadStateControl read-back (served via the table-property intercept)
        // must also report Loaded so an ETS verify of OT9 succeeds.
        assert_eq!(
            bau.try_intercept_table_property(OBJ_GROUP_OBJ_TABLE, PropertyId::LoadStateControl, 1),
            Some(alloc::vec![LoadState::Loaded as u8])
        );

        let mut app_ot = Vec::new();
        bau.object(OBJ_APP_PROGRAM).unwrap().read_property(
            PropertyId::ObjectType,
            1,
            1,
            &mut app_ot,
        );
        assert_eq!(
            app_ot,
            &[0x00, 0x03],
            "index 4 must be the OT3 application program"
        );
    }

    #[test]
    fn frame_driven_app_program_download_targets_object_index_4() {
        // snapdog's own .knxprod addresses the application program at ObjIdx="4"
        // (LdCtrlRelSegment LsmIdx=4 / LdCtrlWriteRelMem ObjIdx=4 /
        // LdCtrlLoadImageProp ObjIdx=4 PropId=27). With OT9 absent the app program
        // sat at index 3 and object index 4 was None, so ETS's load-state writes to
        // ObjIdx 4 were silently dropped and the program never loaded — a
        // self-inflicted download blocker. This drives that exact recipe.
        const ETS: u16 = 0xFFB1;
        const DEV: u16 = 0x1101;
        const LSC: u8 = PropertyId::LoadStateControl as u8;

        let mut bau = test_bau();
        let send = |bau: &mut Bau, apdu: &[u8]| {
            let frame = CemiFrame::parse(&ind_frame(ETS, DEV, apdu)).unwrap();
            bau.process_frame(&frame, 0);
        };

        assert_eq!(
            OBJ_APP_PROGRAM, 4,
            "ETS addresses the app program at index 4"
        );
        assert_eq!(bau.app_program_object.load_state(), LoadState::Unloaded);
        // The read target for LdCtrlLoadImageProp ObjIdx=4 must exist.
        assert!(
            bau.object(OBJ_APP_PROGRAM).is_some(),
            "object index 4 must exist for the ETS MCB verify"
        );

        // StartLoading → relative-segment alloc (4 bytes) → param write → LoadCompleted.
        send(&mut bau, &prop_write_apdu(OBJ_APP_PROGRAM, LSC, 1, 1, &[1]));
        send(
            &mut bau,
            &prop_write_apdu(
                OBJ_APP_PROGRAM,
                LSC,
                1,
                1,
                &[0x03, 0x0B, 0x00, 0x00, 0x00, 0x04, 0x01, 0x00],
            ),
        );
        send(
            &mut bau,
            &mem_write_apdu(4, 0x0000, &[0xDE, 0xAD, 0xBE, 0xEF]),
        );
        send(&mut bau, &prop_write_apdu(OBJ_APP_PROGRAM, LSC, 1, 1, &[2]));

        // Without the index fix this stays Unloaded (index 4 was None → dropped).
        assert_eq!(
            bau.app_program_object.load_state(),
            LoadState::Loaded,
            "app program at index 4 must load via the ETS ObjIdx=4 procedure"
        );
        assert_eq!(&bau.memory_area[0..4], &[0xDE, 0xAD, 0xBE, 0xEF]);
    }

    /// `A_PropertyValue_Read` APDU (long form): object / PID / count / start index.
    fn prop_read_apdu(obj: u8, pid: u8, count: u8, start: u16) -> Vec<u8> {
        let [hi, lo] = apci_hdr(knx_rs_core::message::ApduType::PropertyValueRead);
        vec![
            hi,
            lo,
            obj,
            pid,
            (count << 4) | ((start >> 8) as u8 & 0x0F),
            (start & 0xFF) as u8,
        ]
    }

    /// Drain one queued `A_PropertyValue_Response` and return its (element count,
    /// value bytes). The response APDU is `[obj, pid, count<<4|start_hi, start_lo,
    /// ..value]` after the core strips the 2 APCI bytes.
    fn drain_prop_response(bau: &mut Bau) -> (u8, Vec<u8>) {
        let frame = bau
            .next_outgoing_frame()
            .expect("a property response frame");
        let Some(Tpdu::Data { apdu, .. }) = frame.tpdu() else {
            panic!("expected a data TPDU");
        };
        assert!(apdu.data.len() >= 4, "property response header present");
        (apdu.data[2] >> 4, apdu.data[4..].to_vec())
    }

    #[test]
    fn management_service_to_other_ia_is_ignored() {
        let mut bau = test_bau(); // our IA is 0x1101
        let apdu = prop_read_apdu(0, PropertyId::ObjectType as u8, 1, 1);

        // A PropertyValueRead addressed to another device (0x1234) must be ignored.
        let other = CemiFrame::parse(&ind_frame(0xFFB1, 0x1234, &apdu)).unwrap();
        bau.process_frame(&other, 0);
        assert!(
            bau.next_outgoing_frame().is_none(),
            "must not answer a management frame addressed to another device"
        );

        // A broadcast-addressed management read must also be ignored.
        let bcast = CemiFrame::parse(&bcast_frame(0xFFB1, &apdu)).unwrap();
        bau.process_frame(&bcast, 0);
        assert!(
            bau.next_outgoing_frame().is_none(),
            "must not answer a management read sent as broadcast"
        );

        // The same read addressed to us IS answered.
        let ours = CemiFrame::parse(&ind_frame(0xFFB1, 0x1101, &apdu)).unwrap();
        bau.process_frame(&ours, 0);
        assert!(
            bau.next_outgoing_frame().is_some(),
            "must answer a management frame addressed to us"
        );
    }

    #[test]
    fn individual_address_write_requires_broadcast() {
        let mut bau = test_bau();
        device_object::set_prog_mode(bau.device_mut(), true);
        let apdu = &[0x00, 0xC0, 0x11, 0x05]; // A_IndividualAddress_Write → 1.1.5

        // Carried on an individual frame (to our IA) it must be ignored — the
        // write is a broadcast-only service.
        let indiv = CemiFrame::parse(&ind_frame(0xFFB1, 0x1101, apdu)).unwrap();
        bau.process_frame(&indiv, 0);
        assert_eq!(
            bau.individual_address().raw(),
            0x1101,
            "individual-addressed A_IndividualAddress_Write must be ignored"
        );

        // As a broadcast it is honored (device is in programming mode).
        let bcast = CemiFrame::parse(&bcast_frame(0xFFB1, apdu)).unwrap();
        bau.process_frame(&bcast, 0);
        assert_eq!(bau.individual_address().raw(), 0x1105);
    }

    #[test]
    fn error_code_reflects_live_load_error_on_address_table() {
        use crate::table_object::LoadError;
        const ETS: u16 = 0xFFB1;
        const DEV: u16 = 0x1101;
        const LSC: u8 = PropertyId::LoadStateControl as u8;
        const ERR: u8 = PropertyId::ErrorCode as u8;

        let mut bau = test_bau();
        let send = |bau: &mut Bau, apdu: &[u8]| {
            let frame = CemiFrame::parse(&ind_frame(ETS, DEV, apdu)).unwrap();
            bau.process_frame(&frame, 0);
        };

        // Drive an undefined load command (0xFF) on the address table (object 1),
        // pushing its load-state machine into Error/UndefinedLoadCommand.
        send(
            &mut bau,
            &prop_write_apdu(OBJ_ADDR_TABLE, LSC, 1, 1, &[0xFF]),
        );
        while bau.next_outgoing_frame().is_some() {} // drain the read-back

        // PID_ERROR_CODE (28) must be served on OT1 (bare InterfaceObject) AND
        // reflect the live error, not a frozen 0.
        send(&mut bau, &prop_read_apdu(OBJ_ADDR_TABLE, ERR, 1, 1));
        let (count, value) = drain_prop_response(&mut bau);
        assert_eq!(count, 1, "ErrorCode must be served on the address table");
        assert_eq!(value, alloc::vec![LoadError::UndefinedLoadCommand as u8]);
    }

    #[test]
    fn device_serves_pid_io_list() {
        const ETS: u16 = 0xFFB1;
        const DEV: u16 = 0x1101;
        const IO_LIST: u8 = PropertyId::IoList as u8;

        // Expected list mirrors the System B object layout: Device(0), Addr(1),
        // Assoc(2), GroupObjTable(9), AppProgram(3) — the OT9 object is present, and
        // there is no IP-parameter object on this device (unlike the C++ 6-element list).
        let expected = [0x00, 0x00, 0x00, 0x01, 0x00, 0x02, 0x00, 0x09, 0x00, 0x03];

        let mut bau = test_bau();
        let send = |bau: &mut Bau, apdu: &[u8]| {
            let frame = CemiFrame::parse(&ind_frame(ETS, DEV, apdu)).unwrap();
            bau.process_frame(&frame, 0);
        };

        // Drift guard: the served list must equal each object's ObjectType, in order.
        let mut direct = Vec::new();
        bau.device()
            .read_property(PropertyId::IoList, 1, 5, &mut direct);
        assert_eq!(direct, &expected, "IO list must mirror the object layout");
        for i in 0..5u8 {
            let ot = u16::from_be_bytes([expected[i as usize * 2], expected[i as usize * 2 + 1]]);
            assert_eq!(
                bau.object(i).unwrap().object_type() as u16,
                ot,
                "IO list element {i} must equal object {i}'s type"
            );
        }

        // Wire path: startIndex==0 returns the element count (5) as a 2-byte word.
        send(&mut bau, &prop_read_apdu(0, IO_LIST, 1, 0));
        assert_eq!(drain_prop_response(&mut bau), (1, alloc::vec![0x00, 0x05]));

        // Wire path: startIndex==1, count=5 returns all five 2-byte object types.
        send(&mut bau, &prop_read_apdu(0, IO_LIST, 5, 1));
        let (count, value) = drain_prop_response(&mut bau);
        assert_eq!(count, 5);
        assert_eq!(value, &expected);

        // PropertyDescriptionRead reports PDT UnsignedInt (0x04), 5 max elements, read-only.
        let desc = bau
            .device()
            .property(PropertyId::IoList)
            .unwrap()
            .description();
        assert_eq!(desc.data_type as u8, 0x04);
        assert_eq!(desc.max_elements, 5);
        assert!(!desc.write_enable);
    }

    #[test]
    fn group_value_write_size_mismatch() {
        let mut bau = test_bau();
        // GO1 has value_size=1 (default). Write 4 bytes from bus.
        let frame = CemiFrame::parse(&[
            0x29, 0x00, 0xBC, 0xE0, 0x11, 0x02, 0x08, 0x01, 0x04, 0x00, 0x80, 0xAA, 0xBB, 0xCC,
        ])
        .unwrap();
        bau.process_frame(&frame, 0);
        // value_from_bus truncates to min(data.len(), go.data.len()) = 1 byte
        assert_eq!(bau.group_objects().get(1).unwrap().value_ref().len(), 1);
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Updated
        );
    }

    #[test]
    fn poll_fairness_multiple_pending() {
        let mut bau = test_bau();
        device_object::set_individual_address(bau.device_mut(), 0x1101);
        // Load address table: 3 group addresses
        bau.address_table_mut()
            .load(&[0x00, 0x03, 0x08, 0x01, 0x08, 0x02, 0x08, 0x03]);
        // Load association table: GA1→GO1, GA2→GO2, GA3→GO3
        bau.association_table_mut().load(&[
            0x00, 0x03, 0x00, 0x01, 0x00, 0x01, 0x00, 0x02, 0x00, 0x02, 0x00, 0x03, 0x00, 0x03,
        ]);
        // Mark tables as loaded for configured() check
        mark_configured(&mut bau);

        // Set WriteRequest on GO 1, 2, 3
        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .write_value(&[0x01]);
        bau.group_objects_mut()
            .get_mut(2)
            .unwrap()
            .write_value(&[0x02]);
        bau.group_objects_mut()
            .get_mut(3)
            .unwrap()
            .write_value(&[0x03]);

        bau.poll(0);
        // All three should have been sent (poll loops while next_pending returns Some)
        let mut sent_count = 0;
        while bau.next_outgoing_frame().is_some() {
            sent_count += 1;
        }
        assert_eq!(sent_count, 3, "all 3 pending GOs should be sent");
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::Transmitting
        );
        assert_eq!(
            bau.group_objects().get(2).unwrap().comm_flag(),
            ComFlag::Transmitting
        );
        assert_eq!(
            bau.group_objects().get(3).unwrap().comm_flag(),
            ComFlag::Transmitting
        );
    }

    #[test]
    fn group_value_read_when_not_configured() {
        let mut bau = test_bau();
        // Don't load table objects → configured() == false
        assert!(!bau.configured());

        bau.group_objects_mut()
            .get_mut(1)
            .unwrap()
            .request_object_read();
        bau.poll(0);
        // No frame should be sent because configured() is false
        assert!(bau.next_outgoing_frame().is_none());
        // GO should still have ReadRequest (not consumed)
        assert_eq!(
            bau.group_objects().get(1).unwrap().comm_flag(),
            ComFlag::ReadRequest
        );
    }
}
