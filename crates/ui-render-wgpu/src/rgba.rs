//! Pixels in memory, on every target: what offscreen rendering reads back, and the
//! images a [`crate::PdfDocument`] embeds.

/// RGBA8 pixels in sRGB, rows top to bottom (as read back from the GPU).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        self.pixels[i..i + 4].try_into().expect("four channels")
    }

    /// Uncompressed.
    pub fn to_png(&self) -> Vec<u8> {
        crate::png::encode(self.width, self.height, &self.pixels)
    }

    pub fn save_png(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        std::fs::write(path, self.to_png())
    }
}
