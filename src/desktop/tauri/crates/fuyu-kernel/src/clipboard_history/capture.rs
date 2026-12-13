pub enum ClipboardCapture {
    Text {
        hash: String,
        text: String,
        preview: String,
        html: Option<String>,
    },
    Files {
        hash: String,
        paths: Vec<String>,
        preview: String,
        pixels: Option<(usize, usize, Vec<u8>)>,
    },
    Image {
        hash: String,
        width: usize,
        height: usize,
        rgba: Vec<u8>,
    },
}

impl ClipboardCapture {
    pub fn hash(&self) -> &str {
        match self {
            Self::Text { hash, .. } | Self::Files { hash, .. } | Self::Image { hash, .. } => hash,
        }
    }
}
