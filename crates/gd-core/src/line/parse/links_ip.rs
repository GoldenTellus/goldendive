//! Host/port checks behind `urllib.parse` (`hostname`, `port`, bracketed hosts).

pub(super) fn bracketed_host_ok(hostname: &str) -> bool {
    if let Some(rest) = hostname
        .strip_prefix('v')
        .or_else(|| hostname.strip_prefix('V'))
    {
        let n = rest.bytes().take_while(u8::is_ascii_hexdigit).count();
        return n > 0
            && rest[n..]
                .strip_prefix('.')
                .is_some_and(|t| !t.is_empty() && !t.contains('\n'));
    }
    ipv4(hostname).is_none() && ipv6(hostname)
}

fn ipv4(s: &str) -> Option<u32> {
    let octets: Vec<&str> = s.split('.').collect();
    if octets.len() != 4 {
        return None;
    }
    octets.iter().try_fold(0u32, |acc, o| {
        let ok = !o.is_empty()
            && o.len() <= 3
            && o.bytes().all(|b| b.is_ascii_digit())
            && (*o == "0" || !o.starts_with('0'));
        let v: u32 = if ok { o.parse().ok()? } else { return None };
        (v <= 255).then_some(acc << 8 | v)
    })
}

fn ipv6(s: &str) -> bool {
    if s.is_empty() || s.contains('%') {
        return false;
    }
    let mut parts: Vec<String> = s.split(':').map(str::to_string).collect();
    if parts.len() < 3 {
        return false;
    }
    if parts.last().is_some_and(|p| p.contains('.')) {
        let Some(v4) = parts.pop().and_then(|p| ipv4(&p)) else {
            return false;
        };
        parts.push(format!("{:x}", v4 >> 16 & 0xFFFF));
        parts.push(format!("{:x}", v4 & 0xFFFF));
    }
    if parts.len() > 9 {
        return false;
    }
    let mut skip = None;
    for (i, p) in parts.iter().enumerate().take(parts.len() - 1).skip(1) {
        if p.is_empty() {
            if skip.is_some() {
                return false;
            }
            skip = Some(i);
        }
    }
    let (hi, lo) = match skip {
        Some(i) => {
            let (mut hi, mut lo) = (i, parts.len() - i - 1);
            if parts[0].is_empty() {
                hi -= 1;
                if hi > 0 {
                    return false;
                }
            }
            let last = parts.len() - 1;
            if parts[last].is_empty() {
                lo -= 1;
                if lo > 0 {
                    return false;
                }
            }
            if 8 < hi + lo + 1 {
                return false;
            }
            (hi, lo)
        }
        None => {
            if parts.len() != 8 || parts[0].is_empty() || parts[7].is_empty() {
                return false;
            }
            (8, 0)
        }
    };
    let hextet =
        |p: &String| !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_hexdigit());
    parts[..hi].iter().all(hextet) && parts[parts.len() - lo..].iter().all(hextet)
}

pub(super) fn host_ok(netloc: &str) -> bool {
    if netloc.contains('@') || netloc.contains('%') || netloc.ends_with(':') {
        return false;
    }
    let (hostname, port) = match netloc.split_once('[') {
        Some((_, bracketed)) => {
            let (h, after) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            (h, after.split_once(':').map_or("", |p| p.1))
        }
        None => netloc.split_once(':').unwrap_or((netloc, "")),
    };
    if hostname.is_empty() {
        return false;
    }
    if port.is_empty() {
        return true;
    }
    if port.len() > 4_300 || !port.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let digits = port.trim_start_matches('0');
    let value = if digits.len() > 5 {
        u32::MAX
    } else {
        digits.parse().unwrap_or(0)
    };
    (1..=65535).contains(&value)
}

pub(super) fn bracketed_netloc_ok(netloc: &str) -> bool {
    let host_port = netloc.rsplit_once('@').map_or(netloc, |p| p.1);
    let hostname = match host_port.split_once('[') {
        Some((before, bracketed)) => {
            if !before.is_empty() {
                return false;
            }
            let (h, port) = bracketed.split_once(']').unwrap_or((bracketed, ""));
            if !port.is_empty() && !port.starts_with(':') {
                return false;
            }
            h
        }
        None => host_port.split_once(':').map_or(host_port, |p| p.0),
    };
    bracketed_host_ok(hostname)
}
