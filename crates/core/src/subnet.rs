use serde::Serialize;
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SubnetInfo {
    pub input: String,
    pub prefix: u8,
    pub netmask: Ipv4Addr,
    pub wildcard: Ipv4Addr,
    pub network: Ipv4Addr,
    pub broadcast: Ipv4Addr,
    pub first_host: Option<Ipv4Addr>,
    pub last_host: Option<Ipv4Addr>,
    pub usable_hosts: u64,
}

/// Parse "192.168.1.10/24" (or a bare IP, treated as /32) and compute subnet details.
pub fn calculate(input: &str) -> Result<SubnetInfo, String> {
    let input = input.trim();
    let (ip_str, prefix) = match input.split_once('/') {
        Some((ip, p)) => {
            let p: u8 = p.trim().parse().map_err(|_| format!("invalid prefix: {p}"))?;
            (ip.trim(), p)
        }
        None => (input, 32),
    };
    if prefix > 32 {
        return Err(format!("prefix must be 0-32, got {prefix}"));
    }
    let ip: Ipv4Addr = ip_str.parse().map_err(|_| format!("invalid IPv4 address: {ip_str}"))?;

    let mask: u32 = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix) };
    let ip_u = u32::from(ip);
    let network = ip_u & mask;
    let broadcast = network | !mask;

    let (first, last, usable) = match prefix {
        32 => (None, None, 1),
        31 => (Some(network), Some(broadcast), 2), // point-to-point (RFC 3021)
        _ => (
            Some(network + 1),
            Some(broadcast - 1),
            (1u64 << (32 - prefix)) - 2,
        ),
    };

    Ok(SubnetInfo {
        input: input.to_string(),
        prefix,
        netmask: Ipv4Addr::from(mask),
        wildcard: Ipv4Addr::from(!mask),
        network: Ipv4Addr::from(network),
        broadcast: Ipv4Addr::from(broadcast),
        first_host: first.map(Ipv4Addr::from),
        last_host: last.map(Ipv4Addr::from),
        usable_hosts: usable,
    })
}

impl SubnetInfo {
    pub fn to_text(&self) -> String {
        let opt = |v: &Option<Ipv4Addr>| v.map(|a| a.to_string()).unwrap_or_else(|| "-".into());
        format!(
            "Network:      {}/{}\nNetmask:      {}\nWildcard:     {}\nBroadcast:    {}\nFirst host:   {}\nLast host:    {}\nUsable hosts: {}",
            self.network, self.prefix, self.netmask, self.wildcard, self.broadcast,
            opt(&self.first_host), opt(&self.last_host), self.usable_hosts
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_24() {
        let s = calculate("192.168.1.10/24").unwrap();
        assert_eq!(s.network, Ipv4Addr::new(192, 168, 1, 0));
        assert_eq!(s.broadcast, Ipv4Addr::new(192, 168, 1, 255));
        assert_eq!(s.netmask, Ipv4Addr::new(255, 255, 255, 0));
        assert_eq!(s.first_host, Some(Ipv4Addr::new(192, 168, 1, 1)));
        assert_eq!(s.last_host, Some(Ipv4Addr::new(192, 168, 1, 254)));
        assert_eq!(s.usable_hosts, 254);
    }

    #[test]
    fn slash_30_and_edges() {
        assert_eq!(calculate("10.0.0.5/30").unwrap().usable_hosts, 2);
        assert_eq!(calculate("10.0.0.5/31").unwrap().usable_hosts, 2);
        assert_eq!(calculate("10.0.0.5/32").unwrap().usable_hosts, 1);
        let all = calculate("0.0.0.0/0").unwrap();
        assert_eq!(all.usable_hosts, (1u64 << 32) - 2);
        assert_eq!(all.broadcast, Ipv4Addr::new(255, 255, 255, 255));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(calculate("300.1.1.1/24").is_err());
        assert!(calculate("10.0.0.1/33").is_err());
        assert!(calculate("hello").is_err());
    }
}
