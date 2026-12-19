//! CPU-side texture container and sampling helpers.

#[derive(Clone, Debug, Default)]
pub struct Texture {
    pub name: String,
    pub width: u32,
    pub height: u32,
    /// Tightly packed RGBA8, top row first (same layout as PNG).
    pub rgba: Vec<u8>,
}

impl Texture {
    pub fn new(name: impl Into<String>, width: u32, height: u32, rgba: Vec<u8>) -> Self {
        debug_assert_eq!(rgba.len(), (width * height * 4) as usize);
        Self {
            name: name.into(),
            width,
            height,
            rgba,
        }
    }

    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.rgba.len() == (self.width * self.height * 4) as usize
    }

    /// Nearest-neighbour sample with clamp-to-edge. Returns linear 0..1 RGBA.
    #[inline]
    pub fn sample_clamped(&self, u: f32, v_up: f32) -> [f32; 4] {
        if !self.is_valid() {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let x = (u.clamp(0.0, 1.0) * self.width as f32)
            .floor()
            .min((self.width - 1) as f32) as u32;
        // Unity UV v=0 is the bottom row; PNG data is top-down.
        let y = ((1.0 - v_up.clamp(0.0, 1.0)) * self.height as f32)
            .floor()
            .min((self.height - 1) as f32) as u32;
        self.texel(x, y)
    }

    /// Bilinear filtered variant (used by the CPU reference backend).
    #[inline]
    pub fn sample_bilinear(&self, u: f32, v_up: f32) -> [f32; 4] {
        if !self.is_valid() {
            return [1.0, 1.0, 1.0, 1.0];
        }
        let x = u.clamp(0.0, 1.0) * (self.width.saturating_sub(1)) as f32;
        let y = (1.0 - v_up.clamp(0.0, 1.0)) * (self.height.saturating_sub(1)) as f32;
        let x0 = x.floor() as u32;
        let y0 = y.floor() as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = x - x0 as f32;
        let ty = y - y0 as f32;
        let c00 = self.texel(x0, y0);
        let c10 = self.texel(x1, y0);
        let c01 = self.texel(x0, y1);
        let c11 = self.texel(x1, y1);
        let mut out = [0.0f32; 4];
        for i in 0..4 {
            let a = c00[i] * (1.0 - tx) + c10[i] * tx;
            let b = c01[i] * (1.0 - tx) + c11[i] * tx;
            out[i] = a * (1.0 - ty) + b * ty;
        }
        out
    }

    #[inline]
    fn texel(&self, x: u32, y: u32) -> [f32; 4] {
        let idx = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[idx] as f32 / 255.0,
            self.rgba[idx + 1] as f32 / 255.0,
            self.rgba[idx + 2] as f32 / 255.0,
            self.rgba[idx + 3] as f32 / 255.0,
        ]
    }
}

/// Convenience wrapper passed to shading code.
#[derive(Clone, Copy, Debug)]
pub struct TextureSample {
    pub rgba: [f32; 4],
}

impl From<TextureSample> for [f32; 4] {
    fn from(s: TextureSample) -> Self {
        s.rgba
    }
}
