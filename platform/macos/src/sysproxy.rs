//! System-proxy control via `networksetup(8)` (Health & Platform Agents).
//!
//! ClashX's "设置为系统代理" toggle maps to macOS' per-service proxy settings.
//! We drive them through the `networksetup` CLI on the primary network service:
//!
//! * enable → `-setwebproxy`, plus `-setsecurewebproxy` and
//!   `-setsocksfirewallproxy` when `cover_https`, plus a LAN/localhost bypass
//!   list via `-setproxybypassdomains`.
//! * disable → `-setwebproxystate <svc> off` (+ secure/socks off).
//!
//! The primary service is resolved from the active interface reported by
//! `route get default` mapped through `-listnetworkserviceorder`. All argument
//! construction is factored into pure helpers so it can be unit-tested without
//! mutating the host's real network settings.

use cc_platform_api::ProxyEndpoint;

/// The set of localhost/LAN destinations that should bypass the proxy. Mirrors
/// what ClashX installs so local and intranet traffic stays direct.
pub const DEFAULT_BYPASS: &[&str] = &[
    "127.0.0.1",
    "192.168.0.0/16",
    "10.0.0.0/8",
    "172.16.0.0/12",
    "localhost",
    "*.local",
    "timestamp.apple.com",
];

/// Build the `networksetup` argv sequences to ENABLE the proxy on `service`.
/// Returns one argv per command (each is a full `networksetup` invocation).
pub fn enable_commands(service: &str, ep: &ProxyEndpoint) -> Vec<Vec<String>> {
    let host = ep.host.clone();
    let port = ep.port.to_string();
    let mut cmds = vec![vec![
        "-setwebproxy".to_string(),
        service.to_string(),
        host.clone(),
        port.clone(),
    ]];
    if ep.cover_https {
        cmds.push(vec![
            "-setsecurewebproxy".to_string(),
            service.to_string(),
            host.clone(),
            port.clone(),
        ]);
        cmds.push(vec![
            "-setsocksfirewallproxy".to_string(),
            service.to_string(),
            host,
            port,
        ]);
    }
    // Install the bypass list so LAN/localhost stay direct.
    let mut bypass = vec!["-setproxybypassdomains".to_string(), service.to_string()];
    bypass.extend(DEFAULT_BYPASS.iter().map(|s| s.to_string()));
    cmds.push(bypass);
    cmds
}

/// Build the `networksetup` argv sequences to DISABLE the proxy on `service`.
pub fn disable_commands(service: &str) -> Vec<Vec<String>> {
    vec![
        vec!["-setwebproxystate".into(), service.into(), "off".into()],
        vec![
            "-setsecurewebproxystate".into(),
            service.into(),
            "off".into(),
        ],
        vec![
            "-setsocksfirewallproxystate".into(),
            service.into(),
            "off".into(),
        ],
    ]
}

/// Parse `networksetup -listnetworkserviceorder` output to map a BSD interface
/// device (e.g. "en0") to its human service name (e.g. "Wi-Fi").
///
/// The relevant lines look like:
/// ```text
/// (1) Wi-Fi
/// (Hardware Port: Wi-Fi, Device: en0)
/// ```
pub fn service_for_device(list_output: &str, device: &str) -> Option<String> {
    let lines: Vec<&str> = list_output.lines().collect();
    for (i, line) in lines.iter().enumerate() {
        if line.contains(&format!("Device: {device})")) {
            // The service name is on the preceding "(N) <name>" line.
            if i > 0 {
                let prev = lines[i - 1].trim();
                if let Some(idx) = prev.find(')') {
                    let name = prev[idx + 1..].trim();
                    if !name.is_empty() {
                        return Some(name.to_string());
                    }
                }
            }
        }
    }
    None
}

/// Parse the default interface device from `route -n get default` output.
/// Looks for the `interface: enX` line.
pub fn default_device(route_output: &str) -> Option<String> {
    for line in route_output.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("interface:") {
            let dev = rest.trim();
            if !dev.is_empty() {
                return Some(dev.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "macos")]
pub mod exec {
    //! Live execution against the OS (macOS only).
    use super::*;
    use cc_contracts::{CcError, CcResult, ErrorDomain};
    use std::process::Command;

    fn run(program: &str, args: &[String], code: u32) -> CcResult<String> {
        let out = Command::new(program).args(args).output().map_err(|e| {
            CcError::new(
                code,
                ErrorDomain::Platform,
                format!("spawn {program} failed: {e}"),
            )
        })?;
        if !out.status.success() {
            return Err(CcError::new(
                code,
                ErrorDomain::Platform,
                format!(
                    "{program} {:?} exited {}: {}",
                    args,
                    out.status,
                    String::from_utf8_lossy(&out.stderr)
                ),
            ));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Resolve the primary network service name (e.g. "Wi-Fi").
    pub fn primary_service(code: u32) -> CcResult<String> {
        let route = run(
            "route",
            &["-n".into(), "get".into(), "default".into()],
            code,
        )?;
        let device = super::default_device(&route)
            .ok_or_else(|| CcError::new(code, ErrorDomain::Platform, "no default interface"))?;
        let order = run("networksetup", &["-listnetworkserviceorder".into()], code)?;
        super::service_for_device(&order, &device).ok_or_else(|| {
            CcError::new(
                code,
                ErrorDomain::Platform,
                format!("no service for device {device}"),
            )
        })
    }

    /// Apply the proxy on the primary service.
    pub fn apply(ep: &ProxyEndpoint) -> CcResult<()> {
        let code = super::super::codes::SET_PROXY_FAILED;
        let service = primary_service(code)?;
        for cmd in super::enable_commands(&service, ep) {
            run("networksetup", &cmd, code)?;
        }
        Ok(())
    }

    /// Clear the proxy on the primary service.
    pub fn clear() -> CcResult<()> {
        let code = super::super::codes::CLEAR_PROXY_FAILED;
        let service = primary_service(code)?;
        for cmd in super::disable_commands(&service) {
            run("networksetup", &cmd, code)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ep() -> ProxyEndpoint {
        ProxyEndpoint {
            host: "127.0.0.1".into(),
            port: 7890,
            cover_https: true,
        }
    }

    #[test]
    fn enable_builds_web_secure_socks_and_bypass() {
        let cmds = enable_commands("Wi-Fi", &ep());
        // web + secure + socks + bypass = 4 commands when cover_https.
        assert_eq!(cmds.len(), 4);
        assert_eq!(cmds[0][0], "-setwebproxy");
        assert_eq!(cmds[0][1], "Wi-Fi");
        assert_eq!(cmds[0][2], "127.0.0.1");
        assert_eq!(cmds[0][3], "7890");
        assert_eq!(cmds[1][0], "-setsecurewebproxy");
        assert_eq!(cmds[2][0], "-setsocksfirewallproxy");
        assert_eq!(cmds[3][0], "-setproxybypassdomains");
        assert!(cmds[3].contains(&"localhost".to_string()));
    }

    #[test]
    fn enable_http_only_when_not_cover_https() {
        let mut e = ep();
        e.cover_https = false;
        let cmds = enable_commands("Wi-Fi", &e);
        // web + bypass = 2 commands.
        assert_eq!(cmds.len(), 2);
        assert_eq!(cmds[0][0], "-setwebproxy");
        assert_eq!(cmds[1][0], "-setproxybypassdomains");
    }

    #[test]
    fn disable_turns_all_three_off() {
        let cmds = disable_commands("Ethernet");
        assert_eq!(cmds.len(), 3);
        assert_eq!(cmds[0], vec!["-setwebproxystate", "Ethernet", "off"]);
        assert_eq!(cmds[1], vec!["-setsecurewebproxystate", "Ethernet", "off"]);
        assert_eq!(
            cmds[2],
            vec!["-setsocksfirewallproxystate", "Ethernet", "off"]
        );
    }

    #[test]
    fn parses_default_device_from_route() {
        let route = "   route to: default\ndestination: default\n   interface: en0\n";
        assert_eq!(default_device(route), Some("en0".to_string()));
    }

    #[test]
    fn maps_device_to_service_name() {
        let order = "An asterisk (*) denotes that a network service is disabled.\n\
(1) Wi-Fi\n\
(Hardware Port: Wi-Fi, Device: en0)\n\
\n\
(2) Thunderbolt Ethernet\n\
(Hardware Port: Thunderbolt Ethernet, Device: en1)\n";
        assert_eq!(service_for_device(order, "en0"), Some("Wi-Fi".to_string()));
        assert_eq!(
            service_for_device(order, "en1"),
            Some("Thunderbolt Ethernet".to_string())
        );
        assert_eq!(service_for_device(order, "en9"), None);
    }
}
