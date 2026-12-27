//! Whether the machine runs on a low battery, from `/sys/class/power_supply` (Linux). Graphics
//! memory is not read here: on Linux the Inference engine reads it from llama.cpp's own report.

use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;

use ep_os::Machine;

/// Low on power from the batteries' `status` and `capacity` files: `None` without a battery,
/// `Some(true)` when one discharges below half.
#[must_use]
pub fn low_on_power(batteries: &[(String, String)]) -> Option<bool> {
    if batteries.is_empty() {
        return None;
    }
    Some(batteries.iter().any(|(status, capacity)| {
        status.trim().eq_ignore_ascii_case("discharging")
            && capacity.trim().parse::<u32>().is_ok_and(|c| c < 50)
    }))
}

fn read_batteries(root: &Path) -> Vec<(String, String)> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return vec![];
    };
    entries
        .flatten()
        .filter(|e| {
            let is = |file: &str, what: &str| {
                std::fs::read_to_string(e.path().join(file)).is_ok_and(|t| t.trim() == what)
            };
            // The battery of a mouse or a headset says nothing about the computer.
            is("type", "Battery") && !is("scope", "Device")
        })
        .filter_map(|e| {
            let status = std::fs::read_to_string(e.path().join("status")).ok()?;
            let capacity = std::fs::read_to_string(e.path().join("capacity")).ok()?;
            Some((status, capacity))
        })
        .collect()
}

/// The machine, as Linux reports it.
#[derive(Clone, Copy, Debug, Default)]
pub struct LinuxMachine;

impl Machine for LinuxMachine {
    fn next_hop(&self, ip: IpAddr) -> Option<String> {
        let IpAddr::V4(ip) = ip else { return None };
        let route = std::fs::read_to_string("/proc/net/route").ok()?;
        let arp = std::fs::read_to_string("/proc/net/arp").ok()?;
        next_hop(&route, &arp, ip)
    }
    fn graphics_used(&self) -> Option<u64> {
        None
    }
    fn low_on_power(&self) -> Option<bool> {
        low_on_power(&read_batteries(Path::new("/sys/class/power_supply")))
    }
    fn memory(&self) -> Option<u64> {
        mem_total(&std::fs::read_to_string("/proc/meminfo").ok()?)
    }
}

/// The hardware address of the next computer on the way to `ip`, from `/proc/net/route` and
/// `/proc/net/arp`. Their addresses are hexadecimal in the byte order of this computer.
fn next_hop(route: &str, arp: &str, ip: Ipv4Addr) -> Option<String> {
    let number = |hex: &str| u32::from_str_radix(hex, 16).ok();
    let to = u32::from_ne_bytes(ip.octets());
    let (_, device, gateway) = route
        .lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let (target, gateway, mask) =
                (number(f.get(1)?)?, number(f.get(2)?)?, number(f.get(7)?)?);
            (to & mask == target).then_some((mask.count_ones(), f[0], gateway))
        })
        .max_by_key(|(ones, _, _)| *ones)?;
    let hop = if gateway == 0 {
        ip
    } else {
        Ipv4Addr::from(gateway.to_ne_bytes())
    }
    .to_string();
    arp.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        let known = f.first() == Some(&hop.as_str()) && f.get(5) == Some(&device);
        let hardware = *f.get(3)?;
        (known && hardware != "00:00:00:00:00:00").then(|| hardware.to_ascii_lowercase())
    })
}

/// `MemTotal` of `/proc/meminfo`, in bytes.
fn mem_total(meminfo: &str) -> Option<u64> {
    let line = meminfo.lines().find(|l| l.starts_with("MemTotal:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_memory_is_read_from_meminfo() {
        let text = "MemTotal:       16314508 kB\nMemFree:         1234 kB\n";
        assert_eq!(mem_total(text), Some(16_314_508 * 1024));
        assert_eq!(mem_total("nothing"), None);
    }

    #[test]
    fn the_next_computer_on_the_way_is_found() {
        // The files are written in the byte order of the computer.
        let hex = |a: [u8; 4]| format!("{:08X}", u32::from_ne_bytes(a));
        let row = |to, by, mask| {
            format!(
                "eth0\t{}\t{}\t0003\t0\t0\t100\t{}\t0\t0\t0\n",
                hex(to),
                hex(by),
                hex(mask)
            )
        };
        let route = format!(
            "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n{}{}",
            row([0; 4], [192, 168, 1, 1], [0; 4]),
            row([192, 168, 1, 0], [0; 4], [255, 255, 255, 0]),
        );
        let arp = "IP address       HW type     Flags       HW address            Mask     Device
192.168.1.20     0x1         0x2         AA:bb:cc:00:00:20     *        eth0
192.168.1.1      0x1         0x2         aa:bb:cc:00:00:01     *        eth0
192.168.1.30     0x1         0x0         00:00:00:00:00:00     *        eth0
";
        let hop = |ip: [u8; 4]| next_hop(&route, arp, ip.into());
        assert_eq!(hop([192, 168, 1, 20]).as_deref(), Some("aa:bb:cc:00:00:20"));
        assert_eq!(hop([10, 0, 0, 5]).as_deref(), Some("aa:bb:cc:00:00:01"));
        assert_eq!(hop([192, 168, 1, 30]), None);
        assert_eq!(hop([192, 168, 1, 40]), None);
    }

    #[test]
    fn a_battery_below_half_and_discharging_is_low() {
        let b = |s: &str, c: &str| (s.to_string(), c.to_string());
        assert_eq!(low_on_power(&[]), None);
        assert_eq!(low_on_power(&[b("Discharging\n", "42\n")]), Some(true));
        assert_eq!(low_on_power(&[b("Charging\n", "12\n")]), Some(false));
        assert_eq!(low_on_power(&[b("Discharging", "80")]), Some(false));
    }

    #[test]
    fn batteries_are_read_from_their_folder() {
        let d = tempfile::tempdir().unwrap_or_else(|e| unreachable!("{e}"));
        let bat = d.path().join("BAT0");
        let ac = d.path().join("AC");
        for (dir, kind) in [(&bat, "Battery"), (&ac, "Mains")] {
            std::fs::create_dir_all(dir).unwrap_or_else(|e| unreachable!("{e}"));
            std::fs::write(dir.join("type"), kind).unwrap_or_else(|e| unreachable!("{e}"));
        }
        std::fs::write(bat.join("status"), "Discharging\n").unwrap_or_else(|e| unreachable!("{e}"));
        std::fs::write(bat.join("capacity"), "30\n").unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(low_on_power(&read_batteries(d.path())), Some(true));
        // The same battery in a wireless mouse: this computer has none.
        std::fs::write(bat.join("scope"), "Device\n").unwrap_or_else(|e| unreachable!("{e}"));
        assert_eq!(low_on_power(&read_batteries(d.path())), None);
    }
}
