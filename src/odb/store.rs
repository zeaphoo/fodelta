//! Loose object storage: zstd compressed files under `objects/xx/yyyy...`.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const HEADER_LIMIT: usize = 128;
const STABLE_READ_ATTEMPTS: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileFingerprint {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    mtime: (i64, i64),
    #[cfg(unix)]
    ctime: (i64, i64),
}

impl FileFingerprint {
    fn from_metadata(metadata: &fs::Metadata) -> Self {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Self {
                len: metadata.len(),
                modified: metadata.modified().ok(),
                dev: metadata.dev(),
                ino: metadata.ino(),
                mtime: (metadata.mtime(), metadata.mtime_nsec()),
                ctime: (metadata.ctime(), metadata.ctime_nsec()),
            }
        }
        #[cfg(not(unix))]
        {
            Self {
                len: metadata.len(),
                modified: metadata.modified().ok(),
            }
        }
    }
}

enum StableAttempt<T> {
    Complete(T),
    Retry,
}

/// Run a streaming read attempt only when the opened file and path metadata
/// stay identical before and after the attempt. Retries a few times so a
/// transient replacement does not surface as a corrupt object.
fn with_stable_file<T>(
    source: &Path,
    mut attempt: impl FnMut(&mut File, u64) -> Result<StableAttempt<T>>,
) -> Result<T> {
    for _ in 0..STABLE_READ_ATTEMPTS {
        let mut file = File::open(source)?;
        let before = FileFingerprint::from_metadata(&file.metadata()?);
        let path_before = FileFingerprint::from_metadata(&fs::symlink_metadata(source)?);
        if before != path_before {
            continue;
        }
        let value = match attempt(&mut file, before.len)? {
            StableAttempt::Complete(value) => value,
            StableAttempt::Retry => continue,
        };
        let after = FileFingerprint::from_metadata(&file.metadata()?);
        let path_after = FileFingerprint::from_metadata(&fs::symlink_metadata(source)?);
        if before == after && before == path_after {
            return Ok(value);
        }
    }
    Err(FodeltaError::FileChanged {
        path: source.to_path_buf(),
    })
}

/// Read exactly `expected_len` bytes and confirm the file has no extra byte.
fn read_exact_payload(
    file: &mut File,
    expected_len: u64,
    mut on_chunk: impl FnMut(&[u8]) -> Result<()>,
) -> Result<bool> {
    let mut remaining = expected_len;
    let mut buffer = [0u8; 64 * 1024];
    while remaining > 0 {
        let take = remaining.min(buffer.len() as u64) as usize;
        let read = file.read(&mut buffer[..take])?;
        if read == 0 {
            return Ok(false);
        }
        on_chunk(&buffer[..read])?;
        remaining -= read as u64;
    }
    let mut extra = [0u8; 1];
    Ok(file.read(&mut extra)? == 0)
}

#[derive(Debug, Clone)]
pub struct ObjectPreview {
    pub kind: ObjectKind,
    pub payload_len: u64,
    pub prefix: Vec<u8>,
}
use crate::odb::object::{self, OID_LEN, ObjectId, ObjectKind};
use crate::util::atomic::{TempPath, sync_dir, write_atomic_with};
use crate::{FodeltaError, Result};

pub struct ObjectStore {
    root: PathBuf,
    compression: i32,
    max_object_size: u64,
    fsync: bool,
}

impl ObjectStore {
    pub fn new(root: PathBuf, compression: i32, max_object_size: u64, fsync: bool) -> Self {
        Self {
            root,
            compression,
            max_object_size,
            fsync,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn path_for(&self, oid: ObjectId) -> PathBuf {
        let hex = oid.to_hex();
        self.root.join(&hex[..2]).join(&hex[2..])
    }

    pub fn exists(&self, oid: ObjectId) -> bool {
        self.path_for(oid).is_file()
    }

    pub fn write(&self, kind: ObjectKind, payload: &[u8]) -> Result<ObjectId> {
        if payload.len() as u64 > self.max_object_size {
            return Err(FodeltaError::DataTooLarge {
                size: payload.len() as u64,
                limit: self.max_object_size,
            });
        }
        let bytes = object::encode(kind, payload);
        let oid = object::hash(&bytes);
        if self.exists(oid) {
            return Ok(oid);
        }

        let path = self.path_for(oid);
        let compression = self.compression;
        write_atomic_with(&path, self.fsync, |file| {
            let mut encoder = zstd::stream::write::Encoder::new(file, compression)?;
            encoder.include_checksum(true)?;
            encoder.write_all(&bytes)?;
            encoder.finish()?;
            Ok(())
        })?;
        Ok(oid)
    }

    pub fn write_blob(&self, payload: &[u8]) -> Result<ObjectId> {
        self.write(ObjectKind::Blob, payload)
    }

    fn decoder_for(
        &self,
        oid: ObjectId,
    ) -> Result<zstd::stream::read::Decoder<'static, BufReader<File>>> {
        let path = self.path_for(oid);
        if !path.is_file() {
            return Err(FodeltaError::ObjectNotFound { oid: oid.to_hex() });
        }
        let file = File::open(&path).map_err(|error| FodeltaError::CorruptObject {
            oid: oid.to_hex(),
            reason: format!("cannot open object file: {error}"),
        })?;
        zstd::stream::read::Decoder::new(file).map_err(|error| FodeltaError::CorruptObject {
            oid: oid.to_hex(),
            reason: format!("cannot start zstd decoder: {error}"),
        })
    }

    fn read_header_bytes<R: Read>(&self, reader: &mut R, oid: ObjectId) -> Result<Vec<u8>> {
        let mut header = Vec::new();
        let mut byte = [0u8; 1];
        loop {
            let read = reader
                .read(&mut byte)
                .map_err(|error| FodeltaError::CorruptObject {
                    oid: oid.to_hex(),
                    reason: format!("cannot read object header: {error}"),
                })?;
            if read == 0 {
                return Err(FodeltaError::CorruptObject {
                    oid: oid.to_hex(),
                    reason: "object data ended before header was complete".to_string(),
                });
            }
            header.push(byte[0]);
            if byte[0] == b'\n' {
                return Ok(header);
            }
            if header.len() > HEADER_LIMIT {
                return Err(FodeltaError::CorruptObject {
                    oid: oid.to_hex(),
                    reason: "object header is too long".to_string(),
                });
            }
        }
    }

    fn payload_length(&self, oid: ObjectId, header: &[u8]) -> Result<(ObjectKind, usize)> {
        let header = &header[..header.len().saturating_sub(1)];
        let (kind, len) =
            object::parse_header(header).map_err(|error| FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: error.to_string(),
            })?;
        if len as u64 > self.max_object_size {
            return Err(FodeltaError::ObjectTooLarge {
                oid: oid.to_hex(),
                limit: self.max_object_size,
            });
        }
        Ok((kind, len))
    }

    /// Read only the object header and a bounded payload prefix. Used to
    /// classify a blob before deciding whether its full content is needed.
    pub fn preview(&self, oid: ObjectId, prefix_limit: usize) -> Result<ObjectPreview> {
        let mut decoder = self.decoder_for(oid)?;
        let header = self.read_header_bytes(&mut decoder, oid)?;
        let (kind, len) = self.payload_length(oid, &header)?;
        let take = (prefix_limit as u64).min(len as u64) as usize;
        let mut prefix = vec![0u8; take];
        if take > 0 {
            decoder
                .read_exact(&mut prefix)
                .map_err(|error| FodeltaError::CorruptObject {
                    oid: oid.to_hex(),
                    reason: format!("cannot read object data: {error}"),
                })?;
        }
        Ok(ObjectPreview {
            kind,
            payload_len: len as u64,
            prefix,
        })
    }

    /// Read an object only if its payload fits in `limit`. Returns `Ok(None)`
    /// when the object is larger than `limit`, without decompressing it.
    pub fn read_capped(&self, oid: ObjectId, limit: u64) -> Result<Option<(ObjectKind, Vec<u8>)>> {
        let mut decoder = self.decoder_for(oid)?;
        let header = self.read_header_bytes(&mut decoder, oid)?;
        let (kind, len) = self.payload_length(oid, &header)?;
        if len as u64 > limit {
            return Ok(None);
        }
        let mut payload = Vec::with_capacity(len.min(64 * 1024));
        let mut remaining = len;
        let mut chunk = [0u8; 64 * 1024];
        while remaining > 0 {
            let take = remaining.min(chunk.len());
            decoder.read_exact(&mut chunk[..take]).map_err(|error| {
                FodeltaError::CorruptObject {
                    oid: oid.to_hex(),
                    reason: format!("cannot decompress object: {error}"),
                }
            })?;
            payload.extend_from_slice(&chunk[..take]);
            remaining -= take;
        }
        let mut extra = [0u8; 1];
        let trailing = decoder
            .read(&mut extra)
            .map_err(|error| FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: format!("cannot decompress object: {error}"),
            })?;
        if trailing != 0 {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: "object payload has trailing bytes".to_string(),
            });
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(&header);
        hasher.update(&payload);
        if ObjectId::from_bytes(*hasher.finalize().as_bytes()) != oid {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: "content hash does not match object id".to_string(),
            });
        }
        Ok(Some((kind, payload)))
    }

    pub fn read(&self, oid: ObjectId) -> Result<(ObjectKind, Vec<u8>)> {
        self.read_capped(oid, self.max_object_size)?
            .ok_or_else(|| FodeltaError::ObjectTooLarge {
                oid: oid.to_hex(),
                limit: self.max_object_size,
            })
    }

    /// Hash a file without writing an object. Used by `status` and `diff`.
    pub fn hash_file(&self, source: &Path) -> Result<ObjectId> {
        with_stable_file(source, |file, expected_len| {
            let header = format!("blob {expected_len}\n");
            let mut hasher = blake3::Hasher::new();
            hasher.update(header.as_bytes());
            let stable = read_exact_payload(file, expected_len, |chunk| {
                hasher.update(chunk);
                Ok(())
            })?;
            if !stable {
                return Ok(StableAttempt::Retry);
            }
            Ok(StableAttempt::Complete(ObjectId::from_bytes(
                *hasher.finalize().as_bytes(),
            )))
        })
    }

    pub fn read_blob(&self, oid: ObjectId) -> Result<Vec<u8>> {
        let (kind, payload) = self.read(oid)?;
        if kind != ObjectKind::Blob {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: format!("expected blob, found {}", kind.as_str()),
            });
        }
        Ok(payload)
    }

    pub fn read_blob_capped(&self, oid: ObjectId, limit: u64) -> Result<Option<Vec<u8>>> {
        let Some((kind, payload)) = self.read_capped(oid, limit)? else {
            return Ok(None);
        };
        if kind != ObjectKind::Blob {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: format!("expected blob, found {}", kind.as_str()),
            });
        }
        Ok(Some(payload))
    }

    /// Stream a blob's payload into `writer` without buffering the whole blob.
    pub fn copy_blob_to<W: Write>(&self, oid: ObjectId, writer: &mut W) -> Result<u64> {
        let mut decoder = self.decoder_for(oid)?;
        let header = self.read_header_bytes(&mut decoder, oid)?;
        let (kind, len) = self.payload_length(oid, &header)?;
        if kind != ObjectKind::Blob {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: format!("expected blob, found {}", kind.as_str()),
            });
        }
        let mut hasher = blake3::Hasher::new();
        hasher.update(&header);
        let mut remaining = len;
        let mut buffer = [0u8; 64 * 1024];
        while remaining > 0 {
            let take = remaining.min(buffer.len());
            decoder.read_exact(&mut buffer[..take]).map_err(|error| {
                FodeltaError::CorruptObject {
                    oid: oid.to_hex(),
                    reason: format!("cannot decompress object: {error}"),
                }
            })?;
            writer.write_all(&buffer[..take])?;
            hasher.update(&buffer[..take]);
            remaining -= take;
        }
        let mut extra = [0u8; 1];
        let trailing = decoder
            .read(&mut extra)
            .map_err(|error| FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: format!("cannot decompress object: {error}"),
            })?;
        if trailing != 0 {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: "object payload has trailing bytes".to_string(),
            });
        }
        if ObjectId::from_bytes(*hasher.finalize().as_bytes()) != oid {
            return Err(FodeltaError::CorruptObject {
                oid: oid.to_hex(),
                reason: "content hash does not match object id".to_string(),
            });
        }
        Ok(len as u64)
    }

    /// Hash and store a file without loading it fully into memory.
    pub fn write_file(&self, source: &Path) -> Result<ObjectId> {
        self.write_file_limited(source, None)?
            .ok_or_else(|| FodeltaError::Io(std::io::Error::other("unexpected skipped file")))
    }

    /// Like [`Self::write_file`], but returns `Ok(None)` when the freshly
    /// observed file is larger than `max_size` (an admission limit).
    pub fn write_file_limited(
        &self,
        source: &Path,
        max_size: Option<u64>,
    ) -> Result<Option<ObjectId>> {
        let written = with_stable_file(source, |file, expected_len| {
            if max_size.is_some_and(|limit| expected_len > limit) {
                return Ok(StableAttempt::Complete(None));
            }
            if expected_len > self.max_object_size {
                return Err(FodeltaError::FileTooLarge {
                    path: source.to_path_buf(),
                    size: expected_len,
                    limit: self.max_object_size,
                });
            }

            let header = format!("blob {expected_len}\n");
            let mut hasher = blake3::Hasher::new();
            hasher.update(header.as_bytes());

            fs::create_dir_all(&self.root)?;
            let temp = TempPath::new_in(&self.root)?;
            {
                let output = File::create(temp.path())?;
                let writer = BufWriter::new(output);
                let mut encoder = zstd::stream::write::Encoder::new(writer, self.compression)?;
                encoder.include_checksum(true)?;
                encoder.write_all(header.as_bytes())?;
                let stable = read_exact_payload(file, expected_len, |chunk| {
                    hasher.update(chunk);
                    encoder.write_all(chunk)?;
                    Ok(())
                })?;
                if !stable {
                    return Ok(StableAttempt::Retry);
                }
                let writer = encoder.finish()?;
                let output = writer.into_inner().map_err(|error| error.into_error())?;
                if self.fsync {
                    output.sync_all()?;
                }
            }

            let oid = ObjectId::from_bytes(*hasher.finalize().as_bytes());
            Ok(StableAttempt::Complete(Some((oid, temp))))
        })?;

        let Some((oid, temp)) = written else {
            return Ok(None);
        };
        let destination = self.path_for(oid);
        if destination.is_file() {
            return Ok(Some(oid));
        }
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        temp.persist(&destination)?;
        if self.fsync {
            sync_dir(&self.root)?;
        }
        Ok(Some(oid))
    }

    pub fn iter_oids(&self) -> Result<Vec<ObjectId>> {
        let mut oids = Vec::new();
        let root = match fs::read_dir(&self.root) {
            Ok(root) => root,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(oids),
            Err(error) => return Err(error.into()),
        };
        for prefix in root {
            let prefix = prefix?;
            if !prefix.file_type()?.is_dir() {
                continue;
            }
            let Some(prefix_name) = prefix.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            if prefix_name.len() != 2 {
                continue;
            }
            for entry in fs::read_dir(prefix.path())? {
                let entry = entry?;
                if !entry.file_type()?.is_file() {
                    continue;
                }
                let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if name.len() != OID_LEN * 2 - 2 {
                    continue;
                }
                let hex = format!("{prefix_name}{name}");
                if let Ok(oid) = ObjectId::from_hex(&hex) {
                    oids.push(oid);
                }
            }
        }
        oids.sort();
        Ok(oids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(dir: &Path) -> ObjectStore {
        ObjectStore::new(dir.join("objects"), 3, 1024 * 1024, false)
    }

    #[test]
    fn blob_roundtrip_and_dedup() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let oid = store.write_blob(b"hello").unwrap();
        assert_eq!(store.write_blob(b"hello").unwrap(), oid);
        assert_eq!(store.read_blob(oid).unwrap(), b"hello");
        assert_eq!(store.iter_oids().unwrap(), vec![oid]);

        let mut files = 0;
        for prefix in fs::read_dir(store.root()).unwrap() {
            let prefix = prefix.unwrap();
            files += fs::read_dir(prefix.path()).unwrap().count();
        }
        assert_eq!(files, 1);
    }

    #[test]
    fn corrupt_object_is_detected() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let oid = store.write_blob(b"hello world").unwrap();
        let path = store.path_for(oid);
        let mut bytes = fs::read(&path).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        fs::write(&path, bytes).unwrap();
        assert!(store.read_blob(oid).is_err());
    }

    #[test]
    fn write_file_streams_and_roundtrips() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let source = dir.path().join("input.bin");
        let data: Vec<u8> = (0..300_000).map(|i| (i % 251) as u8).collect();
        fs::write(&source, &data).unwrap();
        let oid = store.write_file(&source).unwrap();
        assert_eq!(store.read_blob(oid).unwrap(), data);
    }

    #[test]
    fn preview_and_capped_read_avoid_full_blob_loads() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let data: Vec<u8> = (0..4096).map(|index| (index % 251) as u8).collect();
        let oid = store.write_blob(&data).unwrap();

        let preview = store.preview(oid, 16).unwrap();
        assert_eq!(preview.kind, ObjectKind::Blob);
        assert_eq!(preview.payload_len, data.len() as u64);
        assert_eq!(preview.prefix, data[..16]);

        assert!(store.read_capped(oid, 16).unwrap().is_none());
        let (_, payload) = store.read_capped(oid, 4096).unwrap().unwrap();
        assert_eq!(payload, data);
    }

    #[test]
    fn stable_read_retries_when_file_changes_between_checkpoints() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("changing.bin");
        fs::write(&path, b"abc").unwrap();
        let mut attempts = 0;
        let length = with_stable_file(&path, |_file, expected_len| {
            attempts += 1;
            if attempts == 1 {
                fs::write(&path, b"abcdef")?;
            }
            Ok(StableAttempt::Complete(expected_len))
        })
        .unwrap();
        assert_eq!(attempts, 2);
        assert_eq!(length, 6);
    }

    #[test]
    fn stable_read_fails_after_persistent_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("always-changing.bin");
        fs::write(&path, b"a").unwrap();
        let mut attempts = 0;
        let error = with_stable_file(&path, |_file, _expected_len| {
            attempts += 1;
            fs::write(&path, vec![b'x'; attempts + 1])?;
            Ok(StableAttempt::Complete(()))
        })
        .unwrap_err();
        assert_eq!(attempts, STABLE_READ_ATTEMPTS);
        assert!(matches!(error, FodeltaError::FileChanged { .. }));
    }

    #[test]
    fn exact_payload_read_detects_length_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("payload.bin");
        fs::write(&path, b"abcde").unwrap();

        let mut file = File::open(&path).unwrap();
        let mut seen = Vec::new();
        assert!(
            !read_exact_payload(&mut file, 4, |chunk| {
                seen.extend_from_slice(chunk);
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(seen, b"abcd");

        let mut file = File::open(&path).unwrap();
        assert!(!read_exact_payload(&mut file, 6, |_| Ok(())).unwrap());

        let mut file = File::open(&path).unwrap();
        let mut seen = Vec::new();
        assert!(
            read_exact_payload(&mut file, 5, |chunk| {
                seen.extend_from_slice(chunk);
                Ok(())
            })
            .unwrap()
        );
        assert_eq!(seen, b"abcde");
    }

    #[test]
    fn write_file_limited_skips_without_creating_objects() {
        let dir = tempfile::tempdir().unwrap();
        let store = store(dir.path());
        let source = dir.path().join("input.bin");
        fs::write(&source, b"0123456789").unwrap();

        assert!(
            store
                .write_file_limited(&source, Some(9))
                .unwrap()
                .is_none()
        );
        assert!(store.iter_oids().unwrap().is_empty());

        let oid = store
            .write_file_limited(&source, Some(10))
            .unwrap()
            .unwrap();
        assert_eq!(store.read_blob(oid).unwrap(), b"0123456789");
    }

    #[test]
    fn rejects_oversized_blob() {
        let dir = tempfile::tempdir().unwrap();
        let store = ObjectStore::new(dir.path().join("objects"), 3, 4, false);
        let err = store.write_blob(b"hello").unwrap_err();
        assert!(matches!(err, FodeltaError::DataTooLarge { .. }));
    }
}
