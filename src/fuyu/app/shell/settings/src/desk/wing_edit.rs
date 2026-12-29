use std::path::PathBuf;

use app_kernel::Preferences;
use app_shell_core::wing::WingSettings;
use serde_json::{Value, json};

use super::WINGS;

pub(super) fn save(kept: &Preferences, settings: &WingSettings) -> Result<Option<PathBuf>, String> {
    let cleaned = settings.clone().cleaned();
    let Value::Object(fields) = serde_json::to_value(&cleaned).map_err(|error| error.to_string())?
    else {
        return Err("invalid wing settings".to_owned());
    };
    kept.edit(|parts| {
        if let Some(existing) = parts.get_mut(WINGS).and_then(Value::as_object_mut) {
            for (key, value) in fields {
                if matches!(key.as_str(), "left" | "right") {
                    if let Some(on) = value.get("on").and_then(Value::as_bool) {
                        let target = existing.entry(key).or_insert_with(|| json!({}));
                        if let Some(side) = target.as_object_mut() {
                            side.insert("on".to_owned(), Value::Bool(on));
                        } else {
                            *target = value;
                        }
                    }
                } else {
                    existing.insert(key, value);
                }
            }
        } else {
            parts.insert(WINGS.to_owned(), Value::Object(fields));
        }
        Ok(None)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_wing_saves_and_side_patches_do_not_lose_updates() {
        let home = tempfile::tempdir().unwrap();
        let kept = Preferences::open(home.path().join("settings.json")).0;
        kept.edit(|parts| {
            parts.insert(
                WINGS.to_owned(),
                json!({"extra": "keep", "right": {"on": false, "along": 0.25}}),
            );
            Ok(())
        })
        .unwrap();
        let left_kept = kept.clone();
        let right_kept = kept.clone();
        let t1 = std::thread::spawn(move || {
            for i in 0..200 {
                let mut settings = WingSettings::default();
                settings.right.on = i % 2 == 1;
                settings.radius = 6.0 + (i % 15) as f64;
                save(&left_kept, &settings).unwrap();
            }
        });
        let t2 = std::thread::spawn(move || {
            for i in 0..200 {
                let along = 0.2 + (i % 50) as f64 * 0.01;
                right_kept
                    .edit(|parts| {
                        let right = parts
                            .entry(WINGS.to_owned())
                            .or_insert_with(|| json!({}))
                            .as_object_mut()
                            .unwrap()
                            .entry("right")
                            .or_insert_with(|| json!({}))
                            .as_object_mut()
                            .unwrap();
                        right.insert("along".to_owned(), json!(along));
                        right.insert("pinned".to_owned(), json!(i % 2 == 1));
                        Ok(())
                    })
                    .unwrap();
            }
        });
        t1.join().unwrap();
        t2.join().unwrap();
        let saved: Value = kept.get(WINGS).unwrap().unwrap();
        assert_eq!(saved["extra"], "keep");
        assert_eq!(saved["right"]["on"], true);
        assert_eq!(saved["right"]["pinned"], true);
        assert_eq!(saved["right"]["along"], json!(0.2 + 49.0 * 0.01));
        assert_eq!(saved["radius"], json!(6.0 + (199 % 15) as f64));
    }
}
