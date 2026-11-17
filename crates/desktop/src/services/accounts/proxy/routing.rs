/// Windows proxy lists use semicolons and optional protocol assignments.
pub(super) fn https_proxy(list: &str) -> Option<&str> {
    let entries = || list.split(';').map(str::trim).filter(|s| !s.is_empty());
    if entries().any(|entry| entry.contains('=')) {
        entries()
            .filter_map(|entry| entry.split_once('='))
            .find(|(scheme, _)| scheme.trim().eq_ignore_ascii_case("https"))
            .map(|(_, endpoint)| endpoint.trim())
            .filter(|s| !s.is_empty())
    } else {
        entries().next()
    }
}

fn wildcard(pattern: &str, value: &str) -> bool {
    let (p, v) = (pattern.as_bytes(), value.as_bytes());
    let (mut i, mut j, mut star, mut retry) = (0, 0, None, 0);
    while j < v.len() {
        if i < p.len() && (p[i] == b'?' || p[i].eq_ignore_ascii_case(&v[j])) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == b'*' {
            star = Some(i);
            i += 1;
            retry = j;
        } else if let Some(s) = star {
            retry += 1;
            j = retry;
            i = s + 1;
        } else {
            return false;
        }
    }
    while i < p.len() && p[i] == b'*' {
        i += 1;
    }
    i == p.len()
}

pub(super) fn bypass(list: &str, host: &str, port: u16) -> bool {
    let authority = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    list.split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|pattern| {
            if pattern.eq_ignore_ascii_case("<local>") {
                return !host.contains('.') && !host.contains(':') && !host.starts_with('[');
            }
            wildcard(pattern, host) || wildcard(pattern, &authority)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protocol_rules_do_not_apply_http_only_proxy_to_https() {
        assert_eq!(
            https_proxy("http=plain:80; https=secure:8080; socks=other:1080"),
            Some("secure:8080")
        );
        assert_eq!(https_proxy("http=plain:80"), None);
        assert_eq!(https_proxy("proxy:3128;backup:3128"), Some("proxy:3128"));
    }
    #[test]
    fn windows_exceptions_match_whole_hosts_and_optional_ports() {
        assert!(bypass(
            "<local>;*.example.test;vault.test:8443",
            "intranet",
            443
        ));
        assert!(bypass("*.example.test", "A.EXAMPLE.TEST", 443));
        assert!(!bypass("*.example.test", "example.test.attacker.test", 443));
        assert!(!bypass("vault.test:8443", "vault.test", 443));
        assert!(bypass("vault.test:8443", "vault.test", 8443));
        assert!(!bypass("<local>", "::1", 443));
    }
}
