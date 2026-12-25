//! Honor of Kings stripped SerializedFile parsers.
//!
//! Ports the UnityPy-based research pipeline (`hok_patch.py` + `hok_extract.py`)
//! to pure Rust: SerializedFile header/object table parsing, Mesh geometry
//! reconstruction (uncompressed channels + PackedBitVector compressed meshes)
//! and Texture2D streaming metadata with ASTC decoding.

pub mod mesh;
pub mod reader;
pub mod sf;
pub mod texture;

pub use mesh::{
    mesh_geometry, parse_mesh, unpack_floats, unpack_ints, ChannelInfo, CompressedMesh, Geometry,
    Mesh, PackedBitVector, StreamInfo, SubMesh,
};
pub use reader::{Cursor, Result, UnityError};
pub use sf::{
    is_serialized_file, parse as parse_serialized_file, ObjectInfo, SerializedFile, TypeInfo,
};
pub use texture::{astc_block_size, decode_astc, parse_texture2d, Texture2D};

/// Streaming-info path hash used by the client to address stream entries.
pub use hok_qts::qhash as stream_path_hash;
