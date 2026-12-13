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
            std::fs::read_to_string(e.path().join("type")).is_ok_and(|t| t.trim() == "Battery")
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
pub struct UnixMachine;

impl Machine for UnixMachine {
    fn graphics_used(&self) -> Option<u64> {
        None
    }
    fn low_on_power(&self) -> Option<bool> {
        low_on_power(&read_batteries(Path::new("/sys/class/power_supply")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }
}
