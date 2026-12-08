use std::time::Instant;

use atalaya_core::{RateCalc, Snapshot, Source, SourceId};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    FreeMibTable, GetIfEntry2, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2,
};
use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

/// Cada cuántas muestras se vuelve a listar las interfaces (altas y bajas de adaptadores).
const REFRESH_EVERY: u32 = 30;

const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_IEEE80211: u32 = 71;

#[derive(Default)]
pub struct Network {
    /// Índices de las interfaces físicas activas.
    indexes: Vec<u32>,
    since_refresh: u32,
    rx: RateCalc,
    tx: RateCalc,
}

impl Network {
    /// Ethernet y Wi-Fi con hardware real y enlace activo. Se excluyen los adaptadores virtuales
    /// (Hyper-V, VPN, loopback) porque repiten el tráfico de la interfaz física.
    fn refresh(&mut self) {
        self.indexes.clear();
        self.since_refresh = 0;
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: la API devuelve una tabla que se libera con FreeMibTable.
        if unsafe { GetIfTable2(&mut table) } != 0 || table.is_null() {
            return;
        }
        // SAFETY: `table` es válido hasta FreeMibTable; `NumEntries` indica cuántas filas hay.
        unsafe {
            let n = (*table).NumEntries as usize;
            let rows = std::slice::from_raw_parts((*table).Table.as_ptr(), n);
            for r in rows {
                let hw = r.InterfaceAndOperStatusFlags._bitfield & 1 != 0; // HardwareInterface
                if hw
                    && r.OperStatus == IfOperStatusUp
                    && matches!(r.Type, IF_TYPE_ETHERNET | IF_TYPE_IEEE80211)
                {
                    self.indexes.push(r.InterfaceIndex);
                }
            }
            FreeMibTable(table.cast());
        }
    }
}

impl Source for Network {
    fn id(&self) -> SourceId {
        SourceId::Network
    }

    fn probe(&mut self, _: &mut Snapshot) -> bool {
        // Se acepta aunque ahora no haya enlace: puede conectarse más tarde.
        let mut table: *mut MIB_IF_TABLE2 = std::ptr::null_mut();
        // SAFETY: igual que en `refresh`.
        let ok = unsafe { GetIfTable2(&mut table) } == 0 && !table.is_null();
        if ok {
            unsafe { FreeMibTable(table.cast()) };
        }
        ok
    }

    fn sample(&mut self, now: Instant, out: &mut Snapshot) {
        if self.since_refresh == 0 || self.since_refresh >= REFRESH_EVERY {
            self.refresh();
        }
        self.since_refresh += 1;

        let (mut rx, mut tx) = (0u64, 0u64);
        for &index in &self.indexes {
            let mut row: MIB_IF_ROW2 = unsafe { std::mem::zeroed() };
            row.InterfaceIndex = index;
            // SAFETY: fila inicializada con el índice que pide la API.
            if unsafe { GetIfEntry2(&mut row) } == 0 {
                rx += row.InOctets;
                tx += row.OutOctets;
            }
        }
        // Si cambia el conjunto de interfaces el total puede retroceder: RateCalc descarta esa muestra.
        out.net.down_bps = self.rx.update(now, rx);
        out.net.up_bps = self.tx.update(now, tx);
    }
}
