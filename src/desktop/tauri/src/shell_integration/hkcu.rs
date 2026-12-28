use fuyu_kernel::shell_integration::registry::Registry;

pub(crate) struct Hkcu;

impl Registry for Hkcu {
    fn read_string(&mut self, key: &str, name: &str) -> Option<String> {
        crate::win32::shell_registry::read_string(key, name)
    }

    fn set_string(&mut self, key: &str, name: &str, data: &str) -> Result<(), String> {
        crate::win32::shell_registry::set_string(key, name, data)
    }

    fn delete_value(&mut self, key: &str, name: &str) -> Result<(), String> {
        crate::win32::shell_registry::delete_value(key, name)
    }

    fn delete_tree(&mut self, key: &str) -> Result<(), String> {
        crate::win32::shell_registry::delete_tree(key)
    }

    fn extension_keys(&mut self) -> Vec<String> {
        crate::win32::shell_registry::extension_class_keys()
    }

    fn class_default(&mut self, class: &str) -> Option<String> {
        crate::win32::shell_registry::class_default(class)
    }

    fn class_values(&mut self, class: &str) -> Vec<String> {
        crate::win32::shell_registry::class_values(class)
    }

    fn class_subkeys(&mut self, class: &str) -> Vec<String> {
        crate::win32::shell_registry::class_subkeys(class)
    }
}
