//! Whether the machine runs on a low battery, from `/sys/class/power_supply` (Linux). Graphics
//! memory is not read here: on Linux the Inference engine reads it from llama.cpp's own report.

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
