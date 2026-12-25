//! Stripped SerializedFile (Unity 2022.3.5f1 / Honor of Kings) container parser.

use crate::reader::{Cursor, Result, UnityError};

#[derive(Clone, Debug)]
pub struct TypeInfo {
    pub class_id: i32,
    pub is_stripped_type: bool,
    pub script_type_index: i16,
    pub type_dependencies: Vec<i32>,
}

#[derive(Clone, Debug)]
pub struct ObjectInfo {
    pub path_id: i64,
    pub byte_offset: usize,
    pub byte_size: usize,
    pub type_id: usize,
    pub class_id: i32,
}

impl ObjectInfo {
    pub fn data<'a>(&self, file: &'a [u8]) -> Result<&'a [u8]> {
        let end = self
            .byte_offset
            .checked_add(self.byte_size)
            .ok_or(UnityError::OutOfBounds(self.byte_offset))?;
        file.get(self.byte_offset..end)
            .ok_or(UnityError::OutOfBounds(self.byte_offset))
    }
}

#[derive(Clone, Debug)]
pub struct SerializedFile<'a> {
    pub raw: &'a [u8],
    pub version: u32,
    pub unity_version: String,
    pub target_platform: i32,
    pub data_offset: u64,
    pub types: Vec<TypeInfo>,
    pub objects: Vec<ObjectInfo>,
}

const CLASS_MESH: i32 = 43;
const CLASS_TEXTURE2D: i32 = 28;

pub fn is_serialized_file(data: &[u8]) -> bool {
    if data.len() < 12 {
        return false;
    }
    let v = u32::from_be_bytes([data[8], data[9], data[10], data[11]]);
    (9..=30).contains(&v)
}

/// Parse the SerializedFile header, type table and object table.
pub fn parse(data: &[u8]) -> Result<SerializedFile<'_>> {
    let mut c = Cursor::new(data);
    // Legacy header prologue: metadataSize, fileSize, version, dataOffset.
    let _metadata_size = c.u32_be()?;
    let _file_size = c.u32_be()?;
    let version = c.u32_be()?;
    let _data_offset = c.u32_be()?;
    if version < 22 {
        return Err(UnityError::Invalid(format!(
            "unsupported SerializedFile version {version}"
        )));
    }
    let endian = c.u8()?;
    if endian != 0 {
        return Err(UnityError::Invalid("big-endian files unsupported".into()));
    }
    let _reserved = c.read_bytes(3)?;
    let _metadata_size = c.u32_be()?;
    let _file_size = c.u64_be()?;
    let data_offset = c.u64_be()?;
    let _unknown = c.u64_be()?;
    let unity_version = c.cstr()?;
    let target_platform = c.i32()?;
    let enable_type_tree = c.bool()?;

    // Honor of Kings strips embedded type trees but keeps per-type dependency
    // lists. Other layouts are not supported.
    let hok_stripped = enable_type_tree && unity_version == "2022.3.5f1";
    if enable_type_tree && !hok_stripped {
        return Err(UnityError::Invalid(format!(
            "embedded type trees not supported (unity {unity_version})"
        )));
    }

    let type_count = c.i32()?;
    if type_count < 0 {
        return Err(UnityError::Invalid("negative type count".into()));
    }
    let mut types = Vec::with_capacity(type_count as usize);
    for _ in 0..type_count {
        let class_id = c.i32()?;
        let is_stripped_type = c.bool()?;
        let script_type_index = c.i16()?;
        if class_id == 114 {
            c.skip(16)?;
        }
        c.skip(16)?; // old_type_hash
        let mut type_dependencies = Vec::new();
        if hok_stripped {
            let n = c.i32()?;
            if n < 0 {
                return Err(UnityError::Invalid("negative type dependency count".into()));
            }
            type_dependencies.reserve(n as usize);
            for _ in 0..n {
                type_dependencies.push(c.i32()?);
            }
        }
        types.push(TypeInfo {
            class_id,
            is_stripped_type,
            script_type_index,
            type_dependencies,
        });
    }

    let object_count = c.i32()?;
    if object_count < 0 {
        return Err(UnityError::Invalid("negative object count".into()));
    }
    let mut objects = Vec::with_capacity(object_count as usize);
    for _ in 0..object_count {
        c.align4()?;
        let path_id = c.i64()?;
        let byte_start = c.i64()?;
        let byte_size = c.u32()?;
        let type_id = c.i32()?;
        let byte_offset = data_offset
            .checked_add(byte_start as u64)
            .ok_or(UnityError::Invalid("object offset overflow".into()))?
            as usize;
        let type_id = type_id.max(0) as usize;
        let class_id = types.get(type_id).map(|t| t.class_id).unwrap_or(-1);
        objects.push(ObjectInfo {
            path_id,
            byte_offset,
            byte_size: byte_size as usize,
            type_id,
            class_id,
        });
    }

    Ok(SerializedFile {
        raw: data,
        version,
        unity_version,
        target_platform,
        data_offset,
        types,
        objects,
    })
}

impl<'a> SerializedFile<'a> {
    pub fn objects_of_class(&self, class_id: i32) -> impl Iterator<Item = &ObjectInfo> {
        self.objects.iter().filter(move |o| o.class_id == class_id)
    }

    pub fn mesh_objects(&self) -> impl Iterator<Item = &ObjectInfo> {
        self.objects_of_class(CLASS_MESH)
    }

    pub fn texture_objects(&self) -> impl Iterator<Item = &ObjectInfo> {
        self.objects_of_class(CLASS_TEXTURE2D)
    }
}
