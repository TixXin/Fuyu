use std::{fs, path::Path};

use super::{store::save_items, FileShelfItem, FileShelfService, FILE_SHELF_FILE_NAME};

fn item(id: &str, path: &str) -> FileShelfItem {
    FileShelfItem {
        id: id.to_string(),
        path: path.to_string(),
        name: path.rsplit('\\').next().unwrap_or(path).to_string(),
        is_dir: false,
        size: 1,
        added_at: 0,
        pinned: id == "pin",
    }
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-shelf-list-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn ids(items: &[FileShelfItem]) -> Vec<&str> {
    items.iter().map(|item| item.id.as_str()).collect()
}

fn stored(path: &Path) -> Vec<FileShelfItem> {
    serde_json::from_slice::<serde_json::Value>(&fs::read(path).expect("read the list")).expect("a readable list")["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| serde_json::from_value(item.clone()).expect("an item"))
        .collect()
}

fn kept_copies(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("list the folder")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with("file-shelf.json.bad-"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_damaged_list_is_kept_and_the_backup_is_used() {
    let dir = temp_dir("damaged");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    let new_file = dir.join("new.txt");
    fs::write(&new_file, b"new").expect("write a file");
    FileShelfService::new(shelf_file.clone())
        .update(|_| vec![item("pin", r"C:\pin.txt"), item("a", r"C:\a.txt")])
        .expect("fill the shelf");
    fs::write(&shelf_file, b"{ \"items\": [ half").expect("damage the list");

    let shelf = FileShelfService::new(shelf_file.clone());
    shelf.add_paths(&[new_file.to_string_lossy().into_owned()]).expect("add to the shelf");

    let names: Vec<String> = stored(&shelf_file).into_iter().map(|item| item.name).collect();
    assert_eq!(names, ["pin.txt", "new.txt", "a.txt"]);
    let kept = kept_copies(&dir);
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(dir.join(&kept[0])).expect("read the kept file"), b"{ \"items\": [ half");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_list_without_a_backup_is_kept_too() {
    let dir = temp_dir("damaged-alone");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    fs::write(&shelf_file, [0_u8; 32]).expect("damage the list");

    let shelf = FileShelfService::new(shelf_file);
    shelf.update(|_| vec![item("a", r"C:\a.txt")]).expect("add to the shelf");

    let kept = kept_copies(&dir);
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read(dir.join(&kept[0])).expect("read the kept file"), [0_u8; 32]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_list_that_is_gone_comes_back_from_the_backup() {
    let dir = temp_dir("gone");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    save_items(&shelf_file, &[item("a", r"C:\a.txt")]).expect("fill the shelf");
    fs::remove_file(&shelf_file).expect("lose the list");

    let shown = FileShelfService::new(shelf_file.clone()).update(|items| items).expect("read the shelf");

    assert_eq!(shown.items.len(), 1);
    assert_eq!(ids(&stored(&shelf_file)), ["a"]);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn a_list_that_cannot_be_read_for_a_moment_is_left_alone_and_read_later() {
    let dir = temp_dir("locked");
    let shelf_file = dir.join(FILE_SHELF_FILE_NAME);
    save_items(&shelf_file, &[item("a", r"C:\a.txt")]).expect("fill the shelf");
    let saved = fs::read(&shelf_file).expect("read the list");
    fs::remove_file(&shelf_file).expect("swap the list for something unreadable");
    fs::create_dir(&shelf_file).expect("a folder cannot be read as a file");

    let shelf = FileShelfService::new(shelf_file.clone());
    assert!(shelf.update(|items| items).is_err());
    assert!(shelf.update(|_| vec![item("b", r"C:\b.txt")]).is_err());
    assert!(shelf_file.is_dir());
    assert!(kept_copies(&dir).is_empty());

    fs::remove_dir(&shelf_file).expect("make it readable again");
    fs::write(&shelf_file, saved).expect("put the list back");
    shelf
        .update(|items| [vec![item("b", r"C:\b.txt")], items].concat())
        .expect("add once it can be read");
    assert_eq!(ids(&stored(&shelf_file)), ["b", "a"]);
    let _ = fs::remove_dir_all(&dir);
}
