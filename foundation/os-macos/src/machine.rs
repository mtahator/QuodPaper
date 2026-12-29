//! Memory and battery of a Mac, from the system's own tools (`sysctl`, `vm_stat`, `pmset`), which are
//! always there. What they say is read by plain functions, tested on every system.

use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use ep_os::Machine;

/// The memory other programs leave, in bytes, from what `vm_stat` says and all of the memory: as
/// Activity Monitor counts it, all but the memory of apps, wired memory and compressed memory. Files
/// kept in memory count as free: the system gives that up when asked.
#[must_use]
pub fn memory_free(vm_stat: &str, total: u64) -> Option<u64> {
    let page: u64 = vm_stat
        .split_once("page size of ")?
        .1
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    let pages = |name: &str| -> Option<u64> {
        let line = vm_stat.lines().find(|l| l.starts_with(name))?;
        line.rsplit(':')
            .next()?
            .trim()
            .trim_end_matches('.')
            .parse()
            .ok()
    };
    let apps = pages("Anonymous pages:")?.saturating_sub(pages("Pages purgeable:")?);
    let used = apps + pages("Pages wired down:")? + pages("Pages occupied by compressor:")?;
    Some(total.saturating_sub(used * page))
}

/// Low on power from what `pmset -g batt` says: `None` without a battery, `Some(true)` when the Mac
/// runs on it and less than half is left.
#[must_use]
pub fn battery_low(pmset: &str) -> Option<bool> {
    let battery = pmset.lines().find(|l| l.contains("InternalBattery"))?;
    let (before, _) = battery.split_once('%')?;
    let left: u32 = before.split_whitespace().next_back()?.parse().ok()?;
    Some(pmset.contains("'Battery Power'") && left < 50)
}

/// `pmset` is a program to start, and work that waits for power asks every few seconds: what it said
/// holds for so long.
const HOLDS: Duration = Duration::from_secs(20);
type Said = Mutex<Option<(Instant, Option<bool>)>>;
static BATTERY: Said = Mutex::new(None);

/// What `slot` holds when it is not older than `holds`, else what `ask` says now.
fn held(slot: &Said, holds: Duration, ask: impl FnOnce() -> Option<bool>) -> Option<bool> {
    let mut slot = slot.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, said)) = *slot
        && at.elapsed() < holds
    {
        return said;
    }
    let said = ask();
    *slot = Some((Instant::now(), said));
    said
}

/// The machine, as macOS reports it.
#[derive(Clone, Copy, Debug, Default)]
pub struct MacMachine;

/// What a tool of the system says.
fn said(program: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The router on the way, from what `route -n get` says; `None` when there is none in between.
#[must_use]
pub fn gateway(route: &str) -> Option<&str> {
    let by = route
        .lines()
        .find_map(|l| l.trim().strip_prefix("gateway:"))?
        .trim();
    by.parse::<IpAddr>().is_ok().then_some(by)
}

/// The hardware address from what `arp -n` says of one computer. A zero at the beginning of a pair
/// is not written there.
#[must_use]
pub fn hardware(arp: &str) -> Option<String> {
    let at = arp.split_once(" at ")?.1.split_whitespace().next()?;
    let pairs: Option<Vec<String>> = at
        .split(':')
        .map(|p| u8::from_str_radix(p, 16).ok().map(|b| format!("{b:02x}")))
        .collect();
    pairs.filter(|p| p.len() == 6).map(|p| p.join(":"))
}

impl Machine for MacMachine {
    fn next_hop(&self, ip: IpAddr) -> Option<String> {
        if ip.is_ipv6() {
            return None;
        }
        let ip = ip.to_string();
        let route = said("/sbin/route", &["-n", "get", &ip])?;
        hardware(&said(
            "/usr/sbin/arp",
            &["-n", gateway(&route).unwrap_or(&ip)],
        )?)
    }
    fn graphics_used(&self) -> Option<u64> {
        None
    }
    fn low_on_power(&self) -> Option<bool> {
        held(&BATTERY, HOLDS, || {
            battery_low(&said("/usr/bin/pmset", &["-g", "batt"])?)
        })
    }
    fn memory(&self) -> Option<u64> {
        said("/usr/sbin/sysctl", &["-n", "hw.memsize"])?
            .trim()
            .parse()
            .ok()
    }
    fn memory_free(&self) -> Option<u64> {
        memory_free(&said("/usr/bin/vm_stat", &[])?, self.memory()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VM_STAT: &str = "Mach Virtual Memory Statistics: (page size of 16384 bytes)
Pages free:                               11523.
Pages active:                            171632.
Pages inactive:                          168541.
Pages speculative:                         2140.
Pages throttled:                              0.
Pages wired down:                        100000.
Pages purgeable:                           5000.
\"Translation faults\":                 123456789.
File-backed pages:                       120000.
Anonymous pages:                         205000.
Pages stored in compressor:              300000.
Pages occupied by compressor:            100000.
";

    #[test]
    fn the_next_computer_on_the_way_is_read() {
        let far = "   route to: 10.0.0.5\ndestination: default\n    gateway: 192.168.1.1\n  interface: en0\n";
        assert_eq!(gateway(far), Some("192.168.1.1"));
        assert_eq!(
            gateway("   route to: 192.168.1.20\n  interface: en0\n"),
            None
        );
        assert_eq!(gateway("    gateway: link#4\n"), None);
        assert_eq!(
            hardware("? (192.168.1.20) at a:bb:cc:0:0:20 on en0 ifscope [ethernet]").as_deref(),
            Some("0a:bb:cc:00:00:20")
        );
        assert_eq!(hardware("? (192.168.1.30) at (incomplete) on en0"), None);
        assert_eq!(hardware("192.168.1.30 (192.168.1.30) -- no entry"), None);
    }

    #[test]
    fn the_battery_is_not_asked_every_time() {
        let slot = Said::default();
        assert_eq!(held(&slot, HOLDS, || Some(true)), Some(true));
        assert_eq!(held(&slot, HOLDS, || Some(false)), Some(true), "held");
        assert_eq!(held(&slot, Duration::ZERO, || Some(false)), Some(false));
    }

    #[test]
    fn what_other_programs_leave_is_counted_as_activity_monitor_does() {
        let total = 16 << 30;
        // 200 000 of apps, 100 000 wired, 100 000 compressed.
        assert_eq!(
            memory_free(VM_STAT, total),
            Some(total - 400_000 * 16_384),
            "files in memory are not in the way"
        );
        assert_eq!(memory_free(VM_STAT, 1 << 30), Some(0));
        assert_eq!(memory_free("something else", total), None);
    }

    #[test]
    fn a_battery_is_low_when_the_mac_runs_on_it_and_half_is_gone() {
        let said = |from: &str, left: &str| {
            format!(
                "Now drawing from '{from}'\n -InternalBattery-0 (id=1234)\t{left}%; discharging; 3:45 remaining present: true\n"
            )
        };
        assert_eq!(battery_low(&said("Battery Power", "42")), Some(true));
        assert_eq!(battery_low(&said("Battery Power", "85")), Some(false));
        assert_eq!(battery_low(&said("AC Power", "12")), Some(false));
        assert_eq!(battery_low("Now drawing from 'AC Power'\n"), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_says_how_much_memory_it_has_and_how_much_is_free() {
        let all = MacMachine.memory().unwrap_or_default();
        let free = MacMachine.memory_free().unwrap_or_default();
        assert!(all >= 1 << 30, "{all}");
        assert!(free > 0 && free < all, "{free} of {all}");
    }
}
