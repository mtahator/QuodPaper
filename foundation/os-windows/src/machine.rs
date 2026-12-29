//! What the machine is doing: memory in use on the graphics cards (performance counters, the same ones
//! the Task Manager shows) and whether it is low on power.

use std::net::IpAddr;
use std::ptr;

use ep_os::Machine;
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetBestRoute2, GetIpNetEntry2, MIB_IPFORWARD_ROW2, MIB_IPNET_ROW2, ResolveIpNetEntry2,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6, SOCKADDR_INET};
use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_LARGE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

/// Less charge than this (percent) is low.
const LOW: u8 = 50;

/// Windows' own numbers.
#[derive(Debug, Default)]
pub struct WinMachine;

/// An IP address as Windows takes it.
fn socket_address(ip: IpAddr) -> SOCKADDR_INET {
    let mut a = SOCKADDR_INET::default();
    match ip {
        IpAddr::V4(v4) => {
            a.Ipv4.sin_family = AF_INET;
            a.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes(v4.octets());
        }
        IpAddr::V6(v6) => {
            a.Ipv6.sin6_family = AF_INET6;
            a.Ipv6.sin6_addr.u.Byte = v6.octets();
        }
    }
    a
}

/// Whether an address of a route is empty: the other computer is in the same network.
#[allow(unsafe_code)]
fn is_empty(a: &SOCKADDR_INET) -> bool {
    // SAFETY: the family says which member was written; every bit pattern is valid for both.
    unsafe {
        if a.si_family == AF_INET6 {
            a.Ipv6.sin6_addr.u.Byte == [0; 16]
        } else {
            a.Ipv4.sin_addr.S_un.S_addr == 0
        }
    }
}

/// A query that is closed when it goes.
struct Query(PDH_HQUERY);
impl Drop for Query {
    #[allow(unsafe_code)]
    fn drop(&mut self) {
        // SAFETY: the handle came from `PdhOpenQueryW` and is closed once.
        unsafe { PdhCloseQuery(self.0) };
    }
}

impl Machine for WinMachine {
    #[allow(unsafe_code)]
    fn next_hop(&self, ip: IpAddr) -> Option<String> {
        let to = socket_address(ip);
        let mut route = MIB_IPFORWARD_ROW2::default();
        let mut own = SOCKADDR_INET::default();
        // SAFETY: the addresses are valid for the call; no interface is named, which is allowed.
        let found = unsafe {
            GetBestRoute2(
                ptr::null(),
                0,
                ptr::null(),
                &raw const to,
                0,
                &raw mut route,
                &raw mut own,
            )
        };
        if found != 0 {
            return None;
        }
        let mut hop = MIB_IPNET_ROW2 {
            Address: if is_empty(&route.NextHop) {
                to
            } else {
                route.NextHop
            },
            InterfaceIndex: route.InterfaceIndex,
            InterfaceLuid: route.InterfaceLuid,
            ..Default::default()
        };
        // SAFETY: the row names an address and its interface, as both calls require.
        let known = unsafe {
            (GetIpNetEntry2(&raw mut hop) == 0 && hop.PhysicalAddressLength > 0)
                || ResolveIpNetEntry2(&raw mut hop, ptr::null()) == 0
        };
        let long = usize::try_from(hop.PhysicalAddressLength).ok()?;
        let hardware = hop.PhysicalAddress.get(..long)?;
        // A tunnel has none.
        (known && hardware.iter().any(|b| *b != 0)).then(|| {
            hardware
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<Vec<_>>()
                .join(":")
        })
    }
    #[allow(unsafe_code)]
    fn memory(&self) -> Option<u64> {
        let mut m = MEMORYSTATUSEX {
            dwLength: u32::try_from(size_of::<MEMORYSTATUSEX>()).ok()?,
            ..Default::default()
        };
        // SAFETY: the structure is valid and its length is set, as the call requires.
        (unsafe { GlobalMemoryStatusEx(&raw mut m) } != 0).then_some(m.ullTotalPhys)
    }
    #[allow(unsafe_code)]
    fn graphics_used(&self) -> Option<u64> {
        let path = super::wide(std::ffi::OsStr::new(
            r"\GPU Adapter Memory(*)\Dedicated Usage",
        ));
        let mut q: PDH_HQUERY = ptr::null_mut();
        // SAFETY: the out pointer is valid for the call.
        if unsafe { PdhOpenQueryW(ptr::null(), 0, &raw mut q) } != 0 {
            return None;
        }
        let q = Query(q);
        let mut counter: PDH_HCOUNTER = ptr::null_mut();
        // SAFETY: the query is open, the path ends with NUL, the out pointer is valid.
        if unsafe { PdhAddEnglishCounterW(q.0, path.as_ptr(), 0, &raw mut counter) } != 0 {
            return None;
        }
        // SAFETY: the query is open.
        if unsafe { PdhCollectQueryData(q.0) } != 0 {
            return None;
        }
        let (mut bytes, mut count) = (0u32, 0u32);
        // SAFETY: asks for the size only; the out pointers are valid.
        let r = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_LARGE,
                &raw mut bytes,
                &raw mut count,
                ptr::null_mut(),
            )
        };
        if r != PDH_MORE_DATA || bytes == 0 || bytes > 1 << 20 {
            return None;
        }
        // Whole items, so that the buffer is aligned for them.
        let size = size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        let mut items: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::new();
        items.resize_with((bytes as usize).div_ceil(size), Default::default);
        // SAFETY: the buffer holds at least `bytes` bytes and is aligned; the out pointers are valid.
        let r = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_LARGE,
                &raw mut bytes,
                &raw mut count,
                items.as_mut_ptr(),
            )
        };
        if r != 0 {
            return None;
        }
        items
            .iter()
            .take(count as usize)
            .filter_map(|i| {
                // SAFETY: the values were formatted with `PDH_FMT_LARGE`, which fills this field.
                let v = unsafe { i.FmtValue.Anonymous.largeValue };
                u64::try_from(v).ok()
            })
            .max()
    }

    #[allow(unsafe_code)]
    fn low_on_power(&self) -> Option<bool> {
        let mut s = SYSTEM_POWER_STATUS::default();
        // SAFETY: the out pointer is valid for the call.
        if unsafe { GetSystemPowerStatus(&raw mut s) } == 0 {
            return None;
        }
        match s.ACLineStatus {
            // 255: unknown.
            0 => Some(s.BatteryLifePercent < LOW),
            1 => Some(false),
            _ => None,
        }
    }
}

#[cfg(test)]
mod next_hop {
    use super::*;

    #[test]
    fn the_next_computer_on_the_way_has_a_hardware_address_or_none() {
        let far = WinMachine.next_hop(IpAddr::from([192, 0, 2, 1]));
        // Without a network, or through a tunnel, there is none.
        if let Some(h) = far {
            assert!(h.split(':').count() >= 6, "{h}");
            assert_eq!(Some(h), WinMachine.next_hop(IpAddr::from([192, 0, 2, 1])));
        }
        assert_eq!(WinMachine.next_hop(IpAddr::from([127, 0, 0, 1])), None);
    }
}
