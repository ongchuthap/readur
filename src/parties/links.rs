//! Links to accounts, read from the address alone: opening one would tell the service who is
//! being looked at.

use regex::Regex;
use url::{Host, Url};

use super::accounts::Identity;
use super::services::{all, IdKind, Pattern, Service};

/// What a link points to.
#[derive(Debug, Clone)]
pub enum Link {
    Account(&'static Service, Identity),
    /// A short link of the service, which does not say whose account it is.
    Short(&'static Service),
    /// Another page of the service: a group, a post, a help page.
    Page(&'static Service),
    Elsewhere,
}

/// The first web address in `text`. Without "https://" in front, only one of a known service is
/// taken for an address: "an.nguyen" is a user name.
pub fn first_in(text: &str) -> Option<Url> {
    text.split_whitespace().find_map(|word| {
        let opened = word.find("http").map_or(word, |at| &word[at..]);
        let word = opened
            .trim_start_matches(['(', '<', '[', '"', '“'])
            .trim_end_matches(['.', ',', ';', ':', '!', ')', '>', ']', '"', '”']);
        let lower = word.to_ascii_lowercase();
        if lower.starts_with("https://") || lower.starts_with("http://") {
            return web(word);
        }
        word.contains('.')
            .then(|| web(&format!("https://{word}")))?
            .filter(is_known)
    })
}

/// `text` as an address that is safe to open: http or https, to a named host, without a user name
/// in front of it that could pass for the host.
pub fn web(text: &str) -> Option<Url> {
    let url = Url::parse(text.trim()).ok()?;
    let safe = matches!(url.scheme(), "http" | "https")
        && matches!(url.host(), Some(Host::Domain(host)) if host.contains('.'))
        && url.username().is_empty()
        && url.password().is_none();
    safe.then_some(url)
}

fn is_known(url: &Url) -> bool {
    !matches!(read(url, None), Link::Elsewhere)
}

/// Whether `host` is `domain` or one of its subdomains.
fn belongs(host: &str, domain: &str) -> bool {
    host.strip_suffix(domain)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
}

/// Whose account `url` is. `chosen` is the service somebody said it is of; some addresses look the
/// same on many servers and are only read when it is known.
pub fn read(url: &Url, chosen: Option<&Service>) -> Link {
    let host = url.host_str().unwrap_or_default();
    if let Some(service) = all().find(|s| is_short(s, host, url.path())) {
        return Link::Short(service);
    }
    for service in all() {
        let links = &service.links;
        let many_servers = links.hosts.is_empty() && service.url_has_server();
        let found = links
            .host_pattern
            .as_ref()
            .filter(|_| !host.starts_with("www."))
            .and_then(|p| identity(service, &p.0, host))
            .or_else(|| identity(service, &links.url_pattern.as_ref()?.0, url.as_str()));
        match found {
            Some(found) if !many_servers || chosen.is_some_and(|c| c.key == service.key) => {
                return Link::Account(service, found)
            }
            _ => {}
        }
    }
    // Of the services at this host, those with the longest name for it.
    let at_host = |s: &'static Service| {
        let hosts = s.links.hosts.iter().filter(|h| belongs(host, h));
        hosts.map(String::len).max().map(|length| (s, length))
    };
    let Some(longest) = all().filter_map(at_host).map(|(_, length)| length).max() else {
        return Link::Elsewhere;
    };
    let services = || {
        all()
            .filter_map(at_host)
            .filter(|(_, length)| *length == longest)
            .map(|(s, _)| s)
    };
    services()
        .find_map(|s| on_path(s, url).map(|found| Link::Account(s, found)))
        .or_else(|| services().next().map(Link::Page))
        .unwrap_or(Link::Elsewhere)
}

fn is_short(service: &Service, host: &str, path: &str) -> bool {
    service.links.opaque.iter().any(|start| {
        let (domain, rest) = start.split_once('/').unwrap_or((start, ""));
        belongs(host, domain) && path[1.min(path.len())..].starts_with(rest)
    })
}

fn on_path(service: &Service, url: &Url) -> Option<Identity> {
    let path = url.path();
    let whole = url.query().map(|query| format!("{path}?{query}"));
    let first = path.trim_start_matches('/').split('/').next()?;
    service.links.paths.iter().find_map(|Pattern(p)| {
        let with_query = p.as_str().contains(r"\?");
        let text = whole.as_deref().filter(|_| with_query).unwrap_or(path);
        identity(service, p, text).filter(|found| {
            let is_page = service.links.reserved.iter();
            found.kind != IdKind::Handle || !is_page.clone().any(|r| r.eq_ignore_ascii_case(first))
        })
    })
}

/// What `pattern` captures in `text`.
fn identity(service: &Service, pattern: &Regex, text: &str) -> Option<Identity> {
    let found = pattern.captures(text)?;
    let part = |name| {
        let part = found.name(name)?.as_str();
        urlencoding::decode(part).ok().map(|p| p.into_owned())
    };
    if let Some(phone) = part("phone") {
        return Identity::new(service, IdKind::Phone, &phone);
    }
    if let Some(id) = part("id") {
        return Identity::new(service, IdKind::UserId, &id);
    }
    let handle = part("handle")?;
    let handle = part("server").map_or(handle.clone(), |server| format!("{handle}@{server}"));
    Identity::new(service, IdKind::Handle, &handle)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `service identifier`, or what else the link is.
    fn told(link: &str) -> String {
        let Some(url) = first_in(link) else {
            return "no link".into();
        };
        match read(&url, None) {
            Link::Account(service, id) => format!("{} {}", service.key, id.text),
            Link::Short(service) => format!("short {}", service.key),
            Link::Page(service) => format!("page {}", service.key),
            Link::Elsewhere => "elsewhere".into(),
        }
    }

    #[test]
    fn links_name_the_service_and_the_account() {
        for (link, wanted) in [
            (
                "https://m.facebook.com/profile.php?id=100000000000001&mibextid=abc",
                "facebook 100000000000001",
            ),
            (
                "https://www.facebook.com/nguyen.van.an.1985?mibextid=x",
                "facebook nguyen.van.an.1985",
            ),
            (
                "facebook.com/people/An-Nguyen/100000000000001/",
                "facebook 100000000000001",
            ),
            ("https://zalo.me/84900000001", "zalo 0900000001"),
            (
                "https://zalo.me/1234567890123456789",
                "zalo_oa 1234567890123456789",
            ),
            (
                "https://www.tiktok.com/@an.nguyen_85?lang=vi",
                "tiktok an.nguyen_85",
            ),
            (
                "https://vn.linkedin.com/in/an-nguyen-1a2b3c",
                "linkedin an-nguyen-1a2b3c",
            ),
            (
                "https://www.linkedin.com/in/nguy%E1%BB%85n-an-1a2b",
                "linkedin nguyễn-an-1a2b",
            ),
            (
                "https://www.linkedin.com/company/cong-ty-sao-mai/",
                "linkedin_company cong-ty-sao-mai",
            ),
            (
                "Trang của An: https://x.com/annguyen, viết hằng ngày",
                "x annguyen",
            ),
            ("https://wa.me/84900000001", "whatsapp 0900000001"),
            ("https://signal.me/#p/+84900000001", "signal 0900000001"),
            ("https://annguyen.wordpress.com/2020/", "wordpress annguyen"),
            (
                "https://www.youtube.com/channel/UCabcdefghijklmnopqrstuv",
                "youtube UCabcdefghijklmnopqrstuv",
            ),
            (
                "https://matrix.to/#/@an:example.org",
                "matrix an:example.org",
            ),
        ] {
            assert_eq!(told(link), wanted, "{link}");
        }
    }

    #[test]
    fn other_pages_are_not_accounts() {
        for (link, wanted) in [
            (
                "https://www.facebook.com/groups/123456789012",
                "page facebook",
            ),
            ("https://www.instagram.com/p/Cabc/", "page instagram"),
            ("https://www.instagram.com/explore/", "page instagram"),
            ("https://www.wordpress.com/", "elsewhere"),
            ("https://www.facebook.com/share/1AbCdEf/", "short facebook"),
            ("https://vt.tiktok.com/ZSabc/", "short tiktok"),
            ("https://zaloapp.com/qr/p/abc123", "short zalo"),
            (
                "https://facebook.com.dang-nhap.example/an.nguyen",
                "elsewhere",
            ),
            ("https://notfacebook.com/an.nguyen", "elsewhere"),
            (
                "https://evil.example/?u=https://signal.me/#p/+84900000001",
                "elsewhere",
            ),
            ("https://mastodon.example/@an", "elsewhere"),
            ("an.nguyen", "no link"),
            ("javascript:alert(1)", "no link"),
            ("https://facebook.com@evil.example/an.nguyen", "no link"),
            ("https://127.0.0.1/an", "no link"),
        ] {
            assert_eq!(told(link), wanted, "{link}");
        }
    }

    #[test]
    fn an_address_many_servers_share_needs_its_service() {
        let url = web("https://mastodon.example/@an").unwrap();
        let mastodon = super::super::services::service("mastodon");
        assert!(matches!(
            read(&url, mastodon),
            Link::Account(_, id) if id.text == "an@mastodon.example"
        ));
    }
}
