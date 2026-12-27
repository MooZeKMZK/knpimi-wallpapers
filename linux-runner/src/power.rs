use std::fs;
use std::path::Path;

pub const DEFAULT_POWER_SUPPLY_DIR: &str = "/sys/class/power_supply";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Ac,
    Battery,
}

pub fn read_power_source() -> PowerSource {
    read_power_source_from(Path::new(DEFAULT_POWER_SUPPLY_DIR))
}

/// Inspects a sysfs power_supply directory (`<dir>/*/status`) to determine whether the host
/// is running on battery power. Falls back cleanly to [`PowerSource::Ac`] when the directory
/// is missing, empty, unreadable, or contains no discharging system battery.
pub fn read_power_source_from(dir: &Path) -> PowerSource {
    let entries = match fs::read_dir(dir) {
        Ok(e) => e,
        Err(_) => return PowerSource::Ac,
    };

    let mut any_charging = false;
    let mut any_discharging = false;

    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }

        // Skip peripheral device batteries (e.g. wireless mice/keyboards with scope="Device").
        if let Ok(scope) = fs::read_to_string(path.join("scope")) {
            if scope.trim().eq_ignore_ascii_case("device") {
                continue;
            }
        }

        // If `type` exists, only consider Battery entries (skip Mains/USB adapters).
        if let Ok(kind) = fs::read_to_string(path.join("type")) {
            if !kind.trim().eq_ignore_ascii_case("battery") {
                continue;
            }
        }

        if let Ok(status) = fs::read_to_string(path.join("status")) {
            let trimmed = status.trim();
            if trimmed.eq_ignore_ascii_case("charging") {
                any_charging = true;
            } else if trimmed.eq_ignore_ascii_case("discharging") {
                any_discharging = true;
            }
        }
    }

    if any_charging {
        PowerSource::Ac
    } else if any_discharging {
        PowerSource::Battery
    } else {
        PowerSource::Ac
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_power_source_reader() {
        let dir = TempDir::new().expect("tempdir");

        // Empty directory -> graceful AC fallback (Review Focus #4)
        assert_eq!(read_power_source_from(dir.path()), PowerSource::Ac);

        // Missing directory -> graceful AC fallback (Review Focus #4)
        let missing = dir.path().join("nonexistent_power_supply");
        assert_eq!(read_power_source_from(&missing), PowerSource::Ac);

        // Discharging battery -> Battery
        let bat0 = dir.path().join("BAT0");
        fs::create_dir(&bat0).expect("mkdir BAT0");
        fs::write(bat0.join("status"), "Discharging\n").expect("write status");
        assert_eq!(read_power_source_from(dir.path()), PowerSource::Battery);

        // Charging / Full / Not charging / Unknown -> Ac
        for status in ["Charging\n", "Full\n", "Not charging\n", "Unknown\n"] {
            fs::write(bat0.join("status"), status).expect("write status");
            assert_eq!(
                read_power_source_from(dir.path()),
                PowerSource::Ac,
                "status {status:?} should report AC"
            );
        }
    }

    #[test]
    fn test_power_source_skips_device_batteries_and_handles_dual_battery() {
        let dir = TempDir::new().expect("tempdir");

        // Wireless mouse / HID device battery must not force Battery mode
        let hid = dir.path().join("hidpp_battery_0");
        fs::create_dir(&hid).expect("mkdir hid");
        fs::write(hid.join("type"), "Battery\n").expect("write type");
        fs::write(hid.join("scope"), "Device\n").expect("write scope");
        fs::write(hid.join("status"), "Discharging\n").expect("write status");
        assert_eq!(read_power_source_from(dir.path()), PowerSource::Ac);

        // Mains entry without status is ignored cleanly
        let ac = dir.path().join("AC");
        fs::create_dir(&ac).expect("mkdir AC");
        fs::write(ac.join("type"), "Mains\n").expect("write type");
        fs::write(ac.join("online"), "0\n").expect("write online");
        assert_eq!(read_power_source_from(dir.path()), PowerSource::Ac);

        // Dual battery: BAT0 Not charging + BAT1 Discharging -> Battery
        let bat0 = dir.path().join("BAT0");
        let bat1 = dir.path().join("BAT1");
        fs::create_dir(&bat0).expect("mkdir BAT0");
        fs::create_dir(&bat1).expect("mkdir BAT1");
        fs::write(bat0.join("status"), "Not charging\n").expect("write BAT0");
        fs::write(bat1.join("status"), "Discharging\n").expect("write BAT1");
        assert_eq!(read_power_source_from(dir.path()), PowerSource::Battery);

        // Dual battery plugged in: BAT0 Charging + BAT1 Discharging -> Ac
        fs::write(bat0.join("status"), "Charging\n").expect("write BAT0");
        assert_eq!(read_power_source_from(dir.path()), PowerSource::Ac);
    }
}
