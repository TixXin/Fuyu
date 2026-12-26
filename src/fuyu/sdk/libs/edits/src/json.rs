//! JSON, with or without comments and trailing commas. A path is the keys from the top.

use jsonc_parser::{
    ParseOptions,
    cst::{CstArray, CstInputValue, CstNode, CstObject, CstObjectProp, CstRootNode},
};
use serde_json::Value;

use crate::{Broken, Edited};

const MARK: char = '\u{feff}';

struct Text {
    root: CstRootNode,
    marked: bool,
}

impl Text {
    fn read(text: &str) -> Result<Self, Broken> {
        let options = ParseOptions {
            allow_comments: true,
            allow_trailing_commas: true,
            allow_loose_object_property_names: false,
            allow_missing_commas: false,
            allow_single_quoted_strings: false,
            allow_hexadecimal_numbers: false,
            allow_unary_plus_numbers: false,
            allow_bare_decimal_point_numbers: false,
            allow_non_finite_numbers: false,
            allow_extended_string_escapes: false,
        };
        let root = CstRootNode::parse(text.trim_start_matches(MARK), &options)
            .map_err(|error| Broken(error.to_string()))?;
        let marked = text.starts_with(MARK);
        Ok(Self { root, marked })
    }

    fn top(&self) -> Result<Option<CstObject>, Broken> {
        match self.root.value() {
            None => Ok(None),
            Some(value) => match value.as_object() {
                Some(object) => Ok(Some(object)),
                None => Err(Broken("it does not hold an object".into())),
            },
        }
    }

    fn prop(&self, path: &[&str]) -> Result<Option<CstObjectProp>, Broken> {
        let Some((last, above)) = path.split_last() else {
            return Err(Broken("the path is empty".into()));
        };
        let Some(mut object) = self.top()? else {
            return Ok(None);
        };
        for key in above {
            match object.get(key).and_then(|prop| prop.object_value()) {
                Some(next) => object = next,
                None => return Ok(None),
            }
        }
        Ok(object.get(last))
    }

    fn holder(&self, above: &[&str]) -> Result<CstObject, Broken> {
        let wrong = |key: &str| Broken(format!("{key} is not an object"));
        self.top()?;
        let mut object = self.root.object_value_or_set();
        for key in above {
            object = object
                .object_value_or_create(key)
                .ok_or_else(|| wrong(key))?;
        }
        Ok(object)
    }

    fn notes(&self) -> Vec<String> {
        fn walk(node: CstNode, into: &mut Vec<String>) {
            if node.is_comment() {
                into.push(node.to_string());
            }
            for child in node.children() {
                walk(child, into);
            }
        }
        let mut found = Vec::new();
        for node in self.root.children() {
            walk(node, &mut found);
        }
        found
    }

    fn write_keeping(self, notes: &[String]) -> Edited {
        if self.notes() != notes {
            return Err(Broken("a comment would be lost".into()));
        }
        Ok(self.write())
    }

    fn write(self) -> String {
        let mark = if self.marked {
            MARK.to_string()
        } else {
            String::new()
        };
        format!("{mark}{}", self.root)
    }
}

fn input(value: &Value) -> CstInputValue {
    match value {
        Value::Null => CstInputValue::Null,
        Value::Bool(value) => CstInputValue::Bool(*value),
        Value::Number(value) => CstInputValue::Number(value.to_string()),
        Value::String(value) => CstInputValue::String(value.clone()),
        Value::Array(items) => CstInputValue::Array(items.iter().map(input).collect()),
        Value::Object(props) => {
            let props = props.iter().map(|(key, value)| (key.clone(), input(value)));
            CstInputValue::Object(props.collect())
        }
    }
}

fn value_of(prop: &CstObjectProp) -> Option<Value> {
    prop.value()?.to_serde_value()
}

/// The whole text as a value; an empty text is an empty object.
pub fn read(text: &str) -> Result<Value, Broken> {
    let text = Text::read(text)?;
    match text.root.value() {
        None => Ok(Value::Object(serde_json::Map::new())),
        Some(value) => value
            .to_serde_value()
            .ok_or_else(|| Broken("it holds something JSON cannot say".into())),
    }
}

/// What is under a path.
pub fn get(text: &str, path: &[&str]) -> Result<Option<Value>, Broken> {
    Ok(Text::read(text)?.prop(path)?.as_ref().and_then(value_of))
}

/// Set what is under a path, making the objects above it.
pub fn set(text: &str, path: &[&str], value: &Value) -> Edited {
    let read = Text::read(text)?;
    let Some((last, above)) = path.split_last() else {
        return Err(Broken("the path is empty".into()));
    };
    let holder = read.holder(above)?;
    match holder.get(last) {
        Some(prop) if value_of(&prop).as_ref() == Some(value) => return Ok(text.to_owned()),
        Some(prop) => {
            if prop.value().is_some_and(|old| commented(&old)) {
                return Err(Broken(format!("a comment inside {last} would be lost")));
            }
            prop.set_value(input(value));
        }
        None => drop(holder.append(last, input(value))),
    }
    Ok(read.write())
}

/// Add an item to the list under a path, making the list. Nothing happens when an equal item is
/// already there.
pub fn add(text: &str, path: &[&str], item: &Value) -> Edited {
    let read = Text::read(text)?;
    let Some((last, above)) = path.split_last() else {
        return Err(Broken("the path is empty".into()));
    };
    let list = read
        .holder(above)?
        .array_value_or_create(last)
        .ok_or_else(|| Broken(format!("{last} is not a list")))?;
    let there = |node: &CstNode| node.to_serde_value().as_ref() == Some(item);
    if list.elements().iter().any(there) {
        return Ok(text.to_owned());
    }
    list.append(input(item));
    Ok(read.write())
}

/// Take out a key, and the objects above it that this leaves empty. Refused when a comment would
/// go with it.
pub fn remove(text: &str, path: &[&str]) -> Edited {
    let read = Text::read(text)?;
    let notes = read.notes();
    let Some(prop) = read.prop(path)? else {
        return Ok(text.to_owned());
    };
    prop.remove();
    for depth in (1..path.len()).rev() {
        match read.prop(&path[..depth])? {
            Some(above) if above.object_value().is_some_and(is_empty) => above.remove(),
            _ => break,
        }
    }
    read.write_keeping(&notes)
}

fn is_empty(object: CstObject) -> bool {
    object.properties().is_empty() && !object.children().iter().any(commented)
}

fn commented(node: &CstNode) -> bool {
    node.is_comment() || node.children().iter().any(commented)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    Untouched,
    Some,
    Nothing,
}

fn says(node: &CstNode, words: &str) -> bool {
    let said = |node: &CstNode| {
        let text = node
            .as_string_lit()
            .and_then(|text| text.decoded_value().ok());
        text.is_some_and(|text| text.contains(words))
    };
    said(node)
        || node
            .as_array()
            .is_some_and(|list| list.elements().iter().any(said))
}

fn is_named(object: &CstObject, words: &str) -> bool {
    let mut values = object
        .properties()
        .into_iter()
        .filter_map(|prop| prop.value());
    values.any(|value| says(&value, words))
}

fn cut_node(node: &CstNode, words: &str) -> Left {
    if let Some(list) = node.as_array() {
        cut_list(&list, words)
    } else if let Some(object) = node.as_object() {
        cut_object(&object, words)
    } else {
        Left::Untouched
    }
}

fn cut_list(list: &CstArray, words: &str) -> Left {
    let mut left = Left::Untouched;
    for item in list.elements() {
        let object = item.as_object();
        let gone = object
            .as_ref()
            .is_some_and(|object| is_named(object, words))
            || match cut_node(&item, words) {
                Left::Untouched => continue,
                Left::Nothing => true,
                Left::Some => object.is_some_and(|object| only_labels(&object)),
            };
        left = Left::Some;
        if gone {
            item.remove();
        }
    }
    match left {
        Left::Some if list.elements().is_empty() && !list.children().iter().any(commented) => Left::Nothing,
        left => left,
    }
}

fn only_labels(object: &CstObject) -> bool {
    let mut values = object
        .properties()
        .into_iter()
        .filter_map(|prop| prop.value());
    values.all(|value| value.as_array().is_none() && value.as_object().is_none())
}

fn cut_object(object: &CstObject, words: &str) -> Left {
    let mut left = Left::Untouched;
    for prop in object.properties() {
        let Some(value) = prop.value() else { continue };
        match cut_node(&value, words) {
            Left::Untouched => continue,
            Left::Nothing => prop.remove(),
            Left::Some => {}
        }
        left = Left::Some;
    }
    match left {
        Left::Some if object.properties().is_empty() && !object.children().iter().any(commented) => Left::Nothing,
        left => left,
    }
}

/// Take out the list items that name something: an object in a list, at any depth below the path,
/// with a text (or a list of texts) that contains `words`. A list this leaves empty goes too, and
/// so does the list item that only wrapped it. Refused when a comment would go with them.
pub fn cut(text: &str, path: &[&str], words: &str) -> Edited {
    if words.trim().is_empty() {
        return Err(Broken("there are no words to look for".into()));
    }
    let read = Text::read(text)?;
    let notes = read.notes();
    let Some(prop) = read.prop(path)? else {
        return Ok(text.to_owned());
    };
    let Some(value) = prop.value() else {
        return Ok(text.to_owned());
    };
    match cut_node(&value, words) {
        Left::Untouched => return Ok(text.to_owned()),
        Left::Nothing => prop.remove(),
        Left::Some => {}
    }
    read.write_keeping(&notes)
}
