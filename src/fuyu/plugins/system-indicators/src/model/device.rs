#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Holders {
    pub camera: Vec<String>,
    pub microphone: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Camera,
    Microphone,
}

pub fn in_use(holders: &Holders) -> Vec<Device> {
    [(Device::Camera, &holders.camera), (Device::Microphone, &holders.microphone)]
        .into_iter()
        .filter(|(_, apps)| !apps.is_empty())
        .map(|(device, _)| device)
        .collect()
}
