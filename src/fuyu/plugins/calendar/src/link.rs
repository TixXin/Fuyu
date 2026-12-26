const SERVICES: &str = "\
meeting.tencent.com /dm/ /p/ /s/
wemeet.tencent.com /
voovmeeting.com /
meeting.wecom.work /
work.weixin.qq.com /webapp/tm/
vc.feishu.cn /j/
vc.larksuite.com /j/
meetings.feishu.cn /
meetings.larksuite.com /
applink.feishu.cn /client/vc/
applink.larksuite.com /client/vc/
meeting.dingtalk.com /
meeting.huaweicloud.com /
zoom.us /j/ /my/ /s/
zoom.com.cn /j/ /my/ /s/
teams.microsoft.com /l/meetup-join/
teams.live.com /meet/
meet.google.com /
webex.com /
meet.jit.si /";

fn stops(c: char) -> bool {
    c.is_whitespace() || "\"'<>()[]{}，。、；：！？（）【】《》「」『』“”‘’".contains(c)
}

pub fn https_links(text: &str) -> impl Iterator<Item = &str> {
    text.split(stops).filter_map(|word| {
        let at = word.to_ascii_lowercase().find("https://")?;
        let link = word[at..].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        (link.len() > 8).then_some(link)
    })
}

pub fn host_of(link: &str) -> &str {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    authority.rsplit('@').next().unwrap_or("")
}

fn under(host: &str, domain: &str) -> bool {
    host == domain || host.strip_suffix(domain).is_some_and(|front| front.ends_with('.'))
}

fn is_meeting(link: &str) -> bool {
    let host = host_of(link).to_ascii_lowercase();
    let after = link.get(8..).unwrap_or("");
    let path = after.find(['/', '?', '#']).map_or("", |at| &after[at..]);
    let path = path.split(['?', '#']).next().unwrap_or("");
    SERVICES.lines().any(|line| {
        let mut words = line.split(' ');
        let domain = words.next().unwrap_or("");
        under(&host, domain) && words.any(|prefix| path.len() > prefix.len() && path.starts_with(prefix))
    })
}

pub fn meeting_link(fields: &[&str]) -> Option<String> {
    fields.iter().find_map(|field| {
        https_links(field).filter(|link| is_meeting(link)).max_by_key(|link| link.len()).map(str::to_owned)
    })
}

pub fn custom_domain(written: &str) -> Option<String> {
    let written = written.trim();
    let rest = match written.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") => rest,
        Some(_) => return None,
        None => written,
    };
    let authority = rest.split(['/', '?', '#']).next()?.to_ascii_lowercase();
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority.as_str(), None),
    };
    if port.is_some_and(|port| port.parse::<u16>().ok().is_none_or(|port| port == 0)) {
        return None;
    }
    let labels: Vec<&str> = host.split('.').collect();
    let plain = |label: &&str| {
        !label.is_empty() && label.len() <= 63 && !label.starts_with('-') && !label.ends_with('-')
            && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let top = labels.last()?;
    let ends = (2..=63).contains(&top.len()) && top.bytes().all(|b| b.is_ascii_lowercase());
    (labels.len() >= 2 && ends && labels.iter().all(plain)).then(|| authority.clone())
}

pub fn custom_link(domain: &str, fields: &[&str]) -> Option<String> {
    fields.iter().find_map(|field| {
        https_links(field)
            .find(|link| {
                let authority = host_of(link).to_ascii_lowercase();
                if domain.contains(':') {
                    authority == domain
                } else {
                    under(authority.split(':').next().unwrap_or(""), domain)
                }
            })
            .map(str::to_owned)
    })
}
