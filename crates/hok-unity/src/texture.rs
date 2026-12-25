//! Texture2D object parser (Unity 2022.3.5f1 tree) and ASTC decoding.

use crate::mesh::StreamInfo;
use crate::reader::{Cursor, Result, UnityError};

#[derive(Clone, Debug, Default)]
pub struct Texture2D {
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub complete_image_size: u32,
    pub format: i32,
    pub mip_count: i32,
    pub stream: StreamInfo,
}

/// Parse a Texture2D object payload. Returns the texture and bytes consumed.
pub fn parse_texture2d(data: &[u8]) -> Result<(Texture2D, usize)> {
    let mut c = Cursor::new(data);
    let name = c.aligned_string()?;
    let _forced_fallback_format = c.i32()?;
    let _downscale_fallback = c.bool()?;
    let _is_alpha_channel_optional = c.bool()?;
    c.align4()?;
    let width = c.i32()? as u32;
    let height = c.i32()? as u32;
    let complete_image_size = c.u32()?;
    let _mips_stripped = c.i32()?;
    let format = c.i32()?;
    let mip_count = c.i32()?;
    let _is_readable = c.bool()?;
    let _is_pre_processed = c.bool()?;
    let _ignore_mipmap_limit = c.bool()?;
    c.align4()?;
    let _mipmap_limit_group_name = c.aligned_string()?;
    let _streaming_mipmaps = c.bool()?;
    c.align4()?;
    let _streaming_mipmaps_priority = c.i32()?;
    c.align4()?;
    let _image_count = c.i32()?;
    let _texture_dimension = c.i32()?;
    // GLTextureSettings: filterMode, aniso, mipBias, wrapU, wrapV, wrapW
    c.skip(24)?;
    let _lightmap_format = c.i32()?;
    let _color_space = c.i32()?;
    // m_PlatformBlob
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative platform blob size".into()));
    }
    c.skip(n as usize)?;
    c.align4()?;
    // inline image data
    let n = c.i32()?;
    if n < 0 {
        return Err(UnityError::Invalid("negative image data size".into()));
    }
    c.skip(n as usize)?;
    c.align4()?;
    // m_StreamData
    let offset = c.u64()?;
    let size = c.u32()?;
    let path = c.aligned_string()?;
    let consumed = c.pos();
    Ok((
        Texture2D {
            name,
            width,
            height,
            complete_image_size,
            format,
            mip_count,
            stream: StreamInfo { offset, size, path },
        },
        consumed,
    ))
}

/// ASTC block footprints for Unity `TextureFormat` values 48..=59.
pub fn astc_block_size(format: i32) -> Option<(u32, u32)> {
    match format {
        48 | 54 => Some((4, 4)),
        49 | 55 => Some((5, 5)),
        50 | 56 => Some((6, 6)),
        51 | 57 => Some((8, 8)),
        52 | 58 => Some((10, 10)),
        53 | 59 => Some((12, 12)),
        _ => None,
    }
}

/// Decode a linear-layout ASTC texture into top-down RGBA8.
pub fn decode_astc(
    data: &[u8],
    width: u32,
    height: u32,
    block_w: u32,
    block_h: u32,
) -> Result<Vec<u8>> {
    let mut rgba = vec![0u8; (width as usize) * (height as usize) * 4];
    let footprint = astc_decode::Footprint::new(block_w, block_h);
    astc_decode::astc_decode(
        std::io::Cursor::new(data),
        width,
        height,
        footprint,
        |x, y, color| {
            let idx = ((y * width + x) * 4) as usize;
            if idx + 4 <= rgba.len() {
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        },
    )?;
    Ok(rgba)
}
