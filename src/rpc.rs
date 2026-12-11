//! Reads a contract's runtime code, storage and `eth_call` answers over JSON-RPC.

use std::net::{IpAddr, ToSocketAddrs};
use std::time::Duration;

use serde_json::{Value, json};

/// The block tags a node accepts.
const TAGS: [&str; 5] = ["latest", "earliest", "pending", "safe", "finalized"];

/// A bad argument as an error message shows it: quoted, and cut short when it is long (the
/// argument can be bytecode passed where an address belongs).
pub fn shown(arg: &str) -> String {
    const MAX: usize = 48;
    match arg.char_indices().nth(MAX) {
        Some((end, _)) => format!("{:?}", format!("{}...", &arg[..end])),
        None => format!("{arg:?}"),
    }
}

/// Parses a 20-byte address, with or without `0x`.
pub fn parse_address(address: &str) -> Result<[u8; 20], String> {
    let a = address.trim();
    let hex = a.strip_prefix("0x").unwrap_or(a);
    if hex.len() != 40 {
        return Err(format!(
            "{} is not an address: it needs 40 hex digits after 0x, not {}",
            shown(address),
            hex.len()
        ));
    }
    let bytes = laymark::hex_decode(hex).ok_or_else(|| {
        format!(
            "{} is not an address: it has characters that are not hex",
            shown(address)
        )
    })?;
    Ok(bytes.try_into().expect("40 hex digits are 20 bytes"))
}

/// Checks a block argument and returns it as a node expects it: a `0x` quantity or a tag.
pub fn normalize_block(block: &str) -> Result<String, String> {
    let b = block.trim();
    if let Ok(n) = b.parse::<u64>() {
        return Ok(format!("0x{n:x}"));
    }
    if let Some(h) = b.strip_prefix("0x")
        && !h.is_empty()
        && let Ok(n) = u64::from_str_radix(h, 16)
    {
        return Ok(format!("0x{n:x}"));
    }
    if TAGS.contains(&b) {
        return Ok(b.to_string());
    }
    Err(format!(
        "{} is not a block number (decimal or 0x hex) or one of {}",
        shown(block),
        TAGS.join(", ")
    ))
}

/// One JSON-RPC call; returns the `result` field.
fn call(url: &str, method: &str, params: Value) -> Result<Value, String> {
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("the RPC URL must start with http:// or https://".into());
    }
    // The URL comes from an MCP tool argument, so an untrusted caller could aim it at the host's
    // own network or a cloud metadata endpoint (SSRF). Refuse hosts that resolve to loopback,
    // link-local, private or unique-local addresses unless the operator opts in.
    check_host(host(url), allow_private())?;
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params});
    // Error messages name the host only: keys sit in the path, the query or the userinfo.
    // Redirects are off: a public endpoint must not be able to bounce the request to a private
    // host and reopen the SSRF the host check closed. The resolver re-checks the addresses the
    // connection actually uses, so a name that passed the up-front check cannot resolve to a
    // blocked address at connect time (DNS rebinding).
    let allow = allow_private();
    let agent = ureq::AgentBuilder::new()
        .redirects(0)
        .resolver(
            move |netloc: &str| -> std::io::Result<Vec<std::net::SocketAddr>> {
                let addrs: Vec<std::net::SocketAddr> = netloc.to_socket_addrs()?.collect();
                if !allow && addrs.iter().any(|sa| blocked_ip(sa.ip())) {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "refusing a private or loopback RPC host",
                    ));
                }
                Ok(addrs)
            },
        )
        .build();
    let resp = agent
        .post(url)
        .timeout(Duration::from_secs(30))
        .send_json(body)
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => {
                format!("rpc request to {} failed: HTTP {code}", host(url))
            }
            ureq::Error::Transport(t) => {
                format!("rpc request to {} failed: {}", host(url), t.kind())
            }
        })?;
    // Redirects are not followed, so a 3xx comes back as the response itself: say so plainly
    // rather than failing later on a body that is not JSON.
    if (300..400).contains(&resp.status()) {
        return Err(format!(
            "rpc request to {} was redirected (HTTP {}); laymark does not follow redirects, so \
pass the endpoint's final URL",
            host(url),
            resp.status()
        ));
    }
    let text = resp
        .into_string() // reads at most 10 MB
        .map_err(|_| format!("rpc response from {} could not be read", host(url)))?;
    let resp: Value =
        serde_json::from_str(&text).map_err(|_| "rpc response is not JSON".to_string())?;
    if let Some(err) = resp.get("error") {
        let msg = err.get("message").and_then(|m| m.as_str()).unwrap_or("");
        return Err(format!(
            "rpc error: {}",
            msg.chars().take(200).collect::<String>()
        ));
    }
    resp.get("result")
        .cloned()
        .ok_or_else(|| "rpc response has no result".to_string())
}

fn hex_result(v: &Value, what: &str) -> Result<Vec<u8>, String> {
    let hex = v
        .as_str()
        .ok_or_else(|| format!("rpc returned {what} that is not a string"))?;
    laymark::hex_decode(hex).ok_or_else(|| format!("rpc returned {what} that is not hex"))
}

/// The runtime code at `address`. `block` is already normalised ([`normalize_block`]). An account
/// without code is an error.
pub fn get_code(url: &str, address: &str, block: &str) -> Result<Vec<u8>, String> {
    let a = parse_address(address)?;
    let result = call(
        url,
        "eth_getCode",
        json!([format!("0x{}", hex_of(&a)), block]),
    )?;
    let code = hex_result(&result, "code")?;
    if code.is_empty() {
        return Err(format!(
            "no code at 0x{} at block {block}: it is a wallet (an externally owned account), \
or a contract that was never deployed or has self-destructed",
            hex_of(&a)
        ));
    }
    Ok(code)
}

/// The 32-byte word in `slot` of `address`.
pub fn get_storage_at(
    url: &str,
    address: &[u8; 20],
    slot: &str,
    block: &str,
) -> Result<[u8; 32], String> {
    let result = call(
        url,
        "eth_getStorageAt",
        json!([format!("0x{}", hex_of(address)), slot, block]),
    )?;
    word(&hex_result(&result, "a storage word")?)
}

/// The 32-byte word `to` returns for `data`, from an `eth_call`.
pub fn call_word(url: &str, to: &[u8; 20], data: &[u8], block: &str) -> Result<[u8; 32], String> {
    let result = call(
        url,
        "eth_call",
        json!([{"to": format!("0x{}", hex_of(to)), "data": format!("0x{}", hex_of(data))}, block]),
    )?;
    word(&hex_result(&result, "a call result")?)
}

/// Right-aligns up to 32 bytes into a word.
fn word(bytes: &[u8]) -> Result<[u8; 32], String> {
    if bytes.len() > 32 {
        return Err("rpc returned more than one word".into());
    }
    let mut w = [0u8; 32];
    w[32 - bytes.len()..].copy_from_slice(bytes);
    Ok(w)
}

pub fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The host (and port) of an endpoint, without scheme, userinfo, path or query.
fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.rsplit_once('@').map_or(authority, |(_, h)| h)
}

/// Whether the operator has opted in to reaching private or loopback RPC hosts (a local node).
fn allow_private() -> bool {
    std::env::var_os("LAYMARK_ALLOW_PRIVATE_RPC")
        .is_some_and(|v| !v.is_empty() && v != "0" && v != "false")
}

/// Addresses an untrusted caller must not be able to reach through the RPC URL: loopback,
/// private, link-local (cloud metadata lives at 169.254.169.254), unique-local, CGNAT, multicast
/// and the unspecified, reserved and "this host" ranges. IPv4-mapped, NAT64 and 6to4 IPv6
/// addresses are judged by the IPv4 address they carry, so a private host cannot hide inside one.
fn blocked_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || o[0] == 0 // 0.0.0.0/8 "this host"
                || o[0] >= 240 // 240.0.0.0/4 reserved
                || (o[0] == 100 && (o[1] & 0xc0) == 64) // 100.64.0.0/10 CGNAT
                || (o[0] == 192 && o[1] == 0 && o[2] == 0) // 192.0.0.0/24 IETF protocol
                || (o[0] == 198 && (o[1] & 0xfe) == 18) // 198.18.0.0/15 benchmarking
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return blocked_ip(IpAddr::V4(v4));
            }
            let s = v6.segments();
            let embedded = |hi: u16, lo: u16| {
                IpAddr::V4(std::net::Ipv4Addr::new(
                    (hi >> 8) as u8,
                    hi as u8,
                    (lo >> 8) as u8,
                    lo as u8,
                ))
            };
            if s[0] == 0x0064 && s[1] == 0xff9b && s[2..6] == [0, 0, 0, 0] {
                return blocked_ip(embedded(s[6], s[7])); // NAT64 64:ff9b::/96
            }
            if s[0] == 0x2002 {
                return blocked_ip(embedded(s[1], s[2])); // 6to4 2002::/16
            }
            if s[0..6] == [0, 0, 0, 0, 0, 0]
                && (s[6] != 0 || s[7] != 0)
                && !(s[6] == 0 && s[7] == 1)
            {
                return blocked_ip(embedded(s[6], s[7])); // ::a.b.c.d IPv4-compatible ::/96
            }
            v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (s[0] & 0xffc0) == 0xfe80 // fe80::/10 link-local
                || (s[0] & 0xffc0) == 0xfec0 // fec0::/10 deprecated site-local
                || (s[0] == 0x2001 && s[1] == 0x0db8) // 2001:db8::/32 documentation
                || (s[0] & 0xfe00) == 0xfc00 // fc00::/7 unique-local
        }
    }
}

/// Resolve `authority` (host, or host:port) and refuse it when any address it resolves to is one
/// an untrusted caller must not reach, unless `allow_private` is set. A host that resolves to
/// several addresses is refused if any one of them is blocked, so a public name that also answers
/// with a private address cannot slip through.
fn check_host(authority: &str, allow_private: bool) -> Result<(), String> {
    if allow_private {
        return Ok(());
    }
    // to_socket_addrs needs a port; a real one is irrelevant to the address check.
    let has_port = if let Some(rest) = authority.strip_prefix('[') {
        rest.contains("]:")
    } else {
        authority.contains(':')
    };
    let hp = if has_port {
        authority.to_string()
    } else {
        format!("{authority}:80")
    };
    let mut addrs = hp
        .to_socket_addrs()
        .map_err(|_| format!("cannot resolve RPC host {authority}"))?
        .peekable();
    if addrs.peek().is_none() {
        return Err(format!("cannot resolve RPC host {authority}"));
    }
    for sa in addrs {
        if blocked_ip(sa.ip()) {
            return Err(format!(
                "refusing RPC host {authority}: it resolves to a private or loopback address. \
Reaching one is a server-side setting: whoever runs laymark sets LAYMARK_ALLOW_PRIVATE_RPC=1 in its \
environment, and a tool call cannot change it"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{blocked_ip, check_host, host};
    use std::net::IpAddr;

    #[test]
    fn refuses_private_and_loopback_hosts() {
        // host-only authorities an untrusted RPC URL must not reach.
        for authority in [
            "127.0.0.1:8545",
            "127.0.0.1",
            "10.0.0.1",
            "192.168.1.1",
            "172.16.5.4",
            "169.254.169.254", // cloud metadata
            "100.64.0.1",      // CGNAT
            "0.0.0.0",
            "[::1]:8545",
            "[::1]",
            "[fc00::1]",
            "[fe80::1]",
        ] {
            let e = check_host(authority, false).unwrap_err();
            assert!(
                e.contains("refusing") && e.contains(authority),
                "{authority}: {e}"
            );
            // The opt-in lets the same host through (resolution is skipped).
            assert!(
                check_host(authority, true).is_ok(),
                "{authority} with opt-in"
            );
        }
    }

    #[test]
    fn allows_public_hosts() {
        for authority in [
            "8.8.8.8:443",
            "8.8.8.8",
            "1.1.1.1",
            "[2606:4700:4700::1111]",
        ] {
            assert!(check_host(authority, false).is_ok(), "{authority}");
        }
    }

    #[test]
    fn blocked_ip_ranges() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.1",
            "169.254.169.254",
            "224.0.0.1",  // multicast
            "240.0.0.1",  // reserved
            "198.18.0.1", // benchmarking
            "::1",
            "fc00::1",
            "ff02::1",            // v6 multicast
            "::ffff:10.0.0.1",    // v4-mapped private
            "64:ff9b::a9fe:a9fe", // NAT64 of 169.254.169.254
            "2002:0a00:0001::1",  // 6to4 of 10.0.0.1
        ] {
            assert!(blocked_ip(ip.parse::<IpAddr>().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "1.1.1.1",
            "2606:4700:4700::1111",
            "64:ff9b::0808:0808", // NAT64 of public 8.8.8.8
            "2002:0808:0808::1",  // 6to4 of public 8.8.8.8
        ] {
            assert!(!blocked_ip(ip.parse::<IpAddr>().unwrap()), "{ip}");
        }
    }

    #[test]
    fn get_code_url_host_is_checked() {
        // get_code refuses a loopback endpoint before any request via check_host(host(url), ..).
        // Testing that composition directly keeps the test independent of the ambient env var.
        let e = check_host(host("http://127.0.0.1:8545/v2/KEY"), false).unwrap_err();
        assert!(
            e.contains("refusing") && e.contains("127.0.0.1:8545") && !e.contains("KEY"),
            "{e}"
        );
    }

    #[test]
    fn host_hides_keys() {
        assert_eq!(host("https://eth.example.com/v2/KEY"), "eth.example.com");
        assert_eq!(host("http://user:PW@127.0.0.1:1"), "127.0.0.1:1");
        assert_eq!(host("http://127.0.0.1:1?apikey=KEY"), "127.0.0.1:1");
        assert_eq!(host("https://h#KEY"), "h");
    }

    #[test]
    fn errors_name_the_host_only() {
        let e = super::get_code(
            "http://user:PW@127.0.0.1:1/KEY?apikey=KEY2",
            &format!("0x{}", "11".repeat(20)),
            "latest",
        )
        .unwrap_err();
        assert!(e.contains("127.0.0.1:1"), "{e}");
        assert!(!e.contains("PW") && !e.contains("KEY"), "{e}");
    }
}
