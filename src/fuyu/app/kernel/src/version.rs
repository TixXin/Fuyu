type Early = (bool, u64, String);

pub(crate) fn rank(version: &str) -> Option<(Vec<u64>, bool, Vec<Early>)> {
    let known = version.split('+').next()?;
    let (core, early) = known.split_once('-').unwrap_or((known, ""));
    let core = core.split('.').map(|part| part.parse().ok());
    let part = |part: &str| match part.parse() {
        Ok(number) => (false, number, String::new()),
        Err(_) => (true, 0, part.to_owned()),
    };
    let early: Vec<Early> = early
        .split('.')
        .filter(|part| !part.is_empty())
        .map(part)
        .collect();
    Some((core.collect::<Option<_>>()?, early.is_empty(), early))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_before_its_release_is_older_than_it() {
        let ordered = [
            "0.9.9",
            "1.0.0-alpha",
            "1.0.0-beta.2",
            "1.0.0-beta.11",
            "1.0.0",
            "1.0.1-beta.1",
            "1.10.0",
        ];
        assert!(ordered.windows(2).all(|two| rank(two[0]) < rank(two[1])));
        assert_eq!(rank("1.0.0+one"), rank("1.0.0+two"));
        assert_eq!(rank("one"), None);
    }
}
