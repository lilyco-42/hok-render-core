//! Binary reader shared by the Hand of Kings object parsers.

use std::fmt;

#[derive(Debug)]
pub enum UnityError {
    OutOfBounds(usize),
    Invalid(String),
    Astc(std::io::Error),
}

impl fmt::Display for UnityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UnityError::OutOfBounds(p) => write!(f, "unexpected end of object data at offset {p}"),
            UnityError::Invalid(msg) => write!(f, "invalid Unity data: {msg}"),
            UnityError::Astc(e) => write!(f, "ASTC decode failed: {e}"),
        }
    }
}

impl std::error::Error for UnityError {}

impl From<std::io::Error> for UnityError {
    fn from(e: std::io::Error) -> Self {
        UnityError::Astc(e)
    }
}

pub type Result<T> = std::result::Result<T, UnityError>;

#[derive(Clone, Copy)]
pub struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    pub fn set_pos(&mut self, pos: usize) {
        self.pos = pos;
    }

    pub fn skip(&mut self, n: usize) -> Result<()> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(UnityError::OutOfBounds(self.pos))?;
        if end > self.data.len() {
            return Err(UnityError::OutOfBounds(self.pos));
        }
        self.pos = end;
        Ok(())
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or(UnityError::OutOfBounds(self.pos))?;
        if end > self.data.len() {
            return Err(UnityError::OutOfBounds(self.pos));
        }
        let s = &self.data[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    pub fn u8(&mut self) -> Result<u8> {
        Ok(self.read_bytes(1)?[0])
    }

    pub fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }

    pub fn u16(&mut self) -> Result<u16> {
        let b = self.read_bytes(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }

    pub fn u32(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn u32_be(&mut self) -> Result<u32> {
        let b = self.read_bytes(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn u64_be(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_be_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }

    pub fn u64(&mut self) -> Result<u64> {
        let b = self.read_bytes(8)?;
        Ok(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    pub fn i64(&mut self) -> Result<i64> {
        Ok(self.u64()? as i64)
    }

    pub fn f32(&mut self) -> Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    pub fn align4(&mut self) -> Result<()> {
        let rem = self.pos % 4;
        if rem != 0 {
            self.skip(4 - rem)?;
        }
        Ok(())
    }

    /// Length-prefixed UTF-8 string followed by 4-byte alignment.
    pub fn aligned_string(&mut self) -> Result<String> {
        let len = self.i32()?;
        if len <= 0 {
            return Ok(String::new());
        }
        let len = len as usize;
        if len > self.remaining() {
            return Ok(String::new());
        }
        let bytes = self.read_bytes(len)?;
        let s = String::from_utf8_lossy(bytes).into_owned();
        self.align4()?;
        Ok(s)
    }

    /// NUL-terminated UTF-8 string.
    pub fn cstr(&mut self) -> Result<String> {
        let start = self.pos;
        while self.pos < self.data.len() {
            if self.data[self.pos] == 0 {
                let s = String::from_utf8_lossy(&self.data[start..self.pos]).into_owned();
                self.pos += 1;
                return Ok(s);
            }
            self.pos += 1;
        }
        Err(UnityError::OutOfBounds(start))
    }

    pub fn byte_vec(&mut self) -> Result<Vec<u8>> {
        let len = self.i32()?;
        if len < 0 {
            return Err(UnityError::Invalid(format!("negative byte length {len}")));
        }
        Ok(self.read_bytes(len as usize)?.to_vec())
    }
}
