//! Wi-Fi choices belong to this computer. Listing them never requests credentials.
use std::process::Command;
use zeroize::Zeroizing;

#[derive(Default)]
pub struct Networks {
    pub names: Vec<String>,
    pub active: Vec<String>,
    #[cfg(target_os = "linux")]
    profiles: std::collections::HashMap<String, String>,
}

fn output(program: &str, args: &[&str]) -> Option<String> {
    let result = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    if !result.status.success() {
        return None;
    }
    String::from_utf8(result.stdout).ok()
}

impl Networks {
    fn add(&mut self, name: &str, active: bool) {
        if name.trim().is_empty()
            || name.len() > 32
            || name.eq_ignore_ascii_case("<redacted>")
            || name.chars().any(char::is_control)
        {
            return;
        }
        if !self.names.iter().any(|n| n == name) {
            self.names.push(name.to_owned());
        }
        if active && !self.active.iter().any(|n| n == name) {
            self.active.push(name.to_owned());
        }
    }

    fn sort(&mut self) {
        self.names
            .sort_by_cached_key(|n| (!self.active.contains(n), n.to_lowercase()));
    }

    #[cfg(any(target_os = "macos", test))]
    fn add_mac(&mut self, current: &str, preferred: &str) {
        if let Some(name) = current
            .trim_end_matches(['\r', '\n'])
            .strip_prefix("Current Wi-Fi Network: ")
        {
            self.add(name, true);
        }
        for line in preferred.lines() {
            if let Some(ssid) = line.strip_prefix('\t') {
                self.add(ssid, false);
            }
        }
    }

    #[cfg(target_os = "macos")]
    pub fn read() -> Self {
        const TOOL: &str = "/usr/sbin/networksetup";
        let ports = output(TOOL, &["-listallhardwareports"]).unwrap_or_default();
        let mut interfaces = ports
            .lines()
            .collect::<Vec<_>>()
            .windows(2)
            .filter(|pair| matches!(pair[0], "Hardware Port: Wi-Fi" | "Hardware Port: AirPort"))
            .filter_map(|pair| pair[1].strip_prefix("Device: "))
            .collect::<Vec<_>>();
        if interfaces.is_empty() {
            interfaces.push("en0");
        }
        let mut networks = Self::default();
        for device in interfaces {
            let current = output(TOOL, &["-getairportnetwork", device]).unwrap_or_default();
            let saved =
                output(TOOL, &["-listpreferredwirelessnetworks", device]).unwrap_or_default();
            networks.add_mac(&current, &saved);
        }
        networks.sort();
        networks
    }

    #[cfg(target_os = "linux")]
    pub fn read() -> Self {
        let mut networks = Self::default();
        let active = output(
            "nmcli",
            &[
                "-t",
                "-e",
                "no",
                "-f",
                "ACTIVE,SSID",
                "device",
                "wifi",
                "list",
                "--rescan",
                "no",
            ],
        )
        .unwrap_or_default();
        for line in active.lines() {
            if let Some(ssid) = line.strip_prefix("yes:") {
                networks.add(ssid, true);
            }
        }
        let profiles =
            output("nmcli", &["-t", "-f", "TYPE,UUID", "connection", "show"]).unwrap_or_default();
        for line in profiles.lines() {
            let Some(("802-11-wireless" | "wifi", id)) = line.split_once(':') else {
                continue;
            };
            // A connection's display name may be unrelated to its Wi-Fi network name.
            if let Some(name) = profile_ssid(id) {
                networks.add(&name, false);
                networks
                    .profiles
                    .entry(name)
                    .or_insert_with(|| id.to_owned());
            }
        }
        if networks.active.is_empty()
            && let Some(name) = epson_protocol::wifi::detect_host_wifi_ssid()
        {
            networks.add(&name, true);
        }
        networks.sort();
        networks
    }

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    pub fn read() -> Self {
        Self::default()
    }

    /// Only called by Connect for the selected SSID. Respect denial and fall back to manual entry.
    pub fn saved_password(&self, ssid: &str) -> Option<Zeroizing<Vec<u8>>> {
        if !self.names.iter().any(|name| name == ssid) {
            return None;
        }
        #[cfg(target_os = "macos")]
        {
            security_framework::passwords::get_generic_password("AirPort", ssid)
                .ok()
                .map(Zeroizing::new)
        }
        #[cfg(target_os = "linux")]
        {
            let id = self.profiles.get(ssid)?;
            if profile_ssid(id)?.as_str() != ssid {
                return None;
            }
            let result = Command::new("nmcli")
                .args([
                    "--show-secrets",
                    "-e",
                    "no",
                    "-g",
                    "802-11-wireless-security.psk",
                    "connection",
                    "show",
                    "uuid",
                    id,
                ])
                .output()
                .ok()?;
            let mut value = Zeroizing::new(result.stdout);
            if !result.status.success() {
                return None;
            }
            if value.last() == Some(&b'\n') {
                value.pop();
            }
            Some(value)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos")))]
        None
    }
}

#[cfg(target_os = "linux")]
fn profile_ssid(id: &str) -> Option<String> {
    let value = output(
        "nmcli",
        &[
            "-e",
            "no",
            "-g",
            "802-11-wireless.ssid",
            "connection",
            "show",
            "uuid",
            id,
        ],
    )?;
    Some(value.trim_end_matches('\n').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn known_networks_preserve_ssids_and_prioritize_active_interfaces() {
        let mut networks = Networks::default();
        networks.add_mac(
            "Current Wi-Fi Network: Work: West\n",
            "Preferred networks on en0:\n\tGuest\n\tWork: West\n\tApt 4\n\t<redacted>\n",
        );
        networks.add_mac(
            "You are not associated with an AirPort network.",
            "\tGuest\n\tguest\n",
        );
        networks.sort();
        assert_eq!(networks.names, ["Work: West", "Apt 4", "Guest", "guest"]);
        assert_eq!(networks.active, ["Work: West"]);
    }
    #[test]
    fn hidden_current_network_does_not_select_the_first_saved_profile() {
        let mut networks = Networks::default();
        networks.add_mac(
            "Current Wi-Fi Network: <redacted>",
            "Preferred networks on en0:\n\tHome\n",
        );
        assert!(networks.active.is_empty());
        assert_eq!(networks.names, ["Home"]);
    }
}
