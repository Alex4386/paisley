//! Constants of the paisley_* API (include/paisley.h) and the formats it reads.

// ── Archive signatures ──
/// PKWARE APPNOTE 4.3.7: local file header "PK\3\4".
pub const ZIP_LOCAL_SIG: &[u8] = b"PK\x03\x04";
/// APPNOTE 4.3.16: end of central directory "PK\5\6" (an empty zip starts with it).
pub const ZIP_EMPTY_SIG: &[u8] = b"PK\x05\x06";
/// 7z format: signature header "7z\xBC\xAF\x27\x1C".
pub const SEVEN_ZIP_SIG: &[u8] = &[0x37, 0x7A, 0xBC, 0xAF, 0x27, 0x1C];
/// RFC 1952: gzip member ID1 ID2.
pub const GZIP_SIG: &[u8] = &[0x1F, 0x8B];
/// POSIX ustar: "ustar" at offset 257 of the first header block.
pub const TAR_MAGIC: &[u8] = b"ustar";
pub const TAR_MAGIC_OFFSET: usize = 257;
/// Bytes read to recognise an archive (covers the tar magic).
pub const SNIFF_BYTES: usize = 512;
/// macOS metadata the browser shell skips in archives (src/shell/archive/constants.ts).
pub const IGNORED_TOP_DIR: &str = "__MACOSX";
pub const IGNORED_FILE_NAME: &str = ".DS_Store";
/// Sibling name used while moving a single top folder's contents up.
pub const HOIST_SUFFIX: &str = ".hoist";
/// Copy buffer while extracting.
pub const COPY_CHUNK: usize = 256 << 10;

// ── WebAssembly plugins (src/host/host-dlls.ts) ──
/// Import module of the plugin API functions.
pub const PLUGIN_IMPORT_MODULE: &str = "env";
/// Export holding the plugin's linear memory.
pub const PLUGIN_MEMORY_EXPORT: &str = "memory";
/// Largest guest memory transfer of one mem_read / mem_write.
pub const MAX_GUEST_TRANSFER: usize = 16 << 20;
/// winerror.h ERROR_GEN_FAILURE: the last error of an export that trapped (as the browser host does).
pub const ERROR_GEN_FAILURE: u32 = 31;
/// Largest JSON a needed-length query returns.
pub const MAX_JSON_BYTES: usize = 1 << 20;

/// Bytes in a megabyte, for messages.
pub const MB: u64 = 1 << 20;
