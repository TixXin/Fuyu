use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct PlatformSupport {
    pub os: &'static str,
    pub unsupported: &'static [&'static str],
    #[serde(rename = "devBuild")]
    pub dev_build: bool,
    #[serde(rename = "storePackage")]
    pub store_package: bool,
}

#[cfg(target_os = "macos")]
const SUPPORT: PlatformSupport = PlatformSupport {
    os: "macos",
    unsupported: &[],
    dev_build: false,
    store_package: false,
};

#[cfg(not(target_os = "macos"))]
const SUPPORT: PlatformSupport = PlatformSupport { os: "windows", unsupported: &[], dev_build: false, store_package: false };

pub fn for_current_os(dev_build: bool, store_package: bool) -> PlatformSupport {
    PlatformSupport { dev_build, store_package, ..SUPPORT }
}

pub fn register(
    table: &mut crate::commands::CommandTable,
    store_package: impl Fn() -> bool + Send + Sync + 'static,
) -> Result<(), String> {
    table.register_typed("get_platform_support", move |_: serde_json::Value, _| {
        Ok(for_current_os(crate::dev_lane::lane().is_some(), store_package()))
    })?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::for_current_os;

    #[test]
    fn each_build_names_its_own_system() {
        let support = for_current_os(false, false);
        if cfg!(target_os = "macos") {
            assert_eq!(support.os, "macos");
            assert!(!support.unsupported.contains(&"screenshot"));
        } else {
            assert_eq!(support.os, "windows");
            assert!(support.unsupported.is_empty());
        }
    }

    #[test]
    fn the_development_flag_reaches_the_frontend_as_dev_build() {
        let support = serde_json::to_value(for_current_os(true, false)).unwrap();
        assert_eq!(support["devBuild"], true);
        assert!(support.get("dev_build").is_none());
        let release = serde_json::to_value(for_current_os(false, true)).unwrap();
        assert_eq!(release["devBuild"], false);
        assert_eq!(release["storePackage"], true);
    }
}
