//! Optional bounded native GL program cache. Exact source/driver identity is
//! stored and compared as well as hashed, so a filename collision is a miss.
use alloc::{format, string::String, vec::Vec};
use glow::HasContext;
use std::{fs, io::Write, path::PathBuf, sync::{Mutex, OnceLock}};

const MAGIC: &[u8; 8] = b"RRCGLB01";
const LIMIT: u64 = 24 * 1024 * 1024;
const MAX_ENTRY: u64 = 4 * 1024 * 1024;
struct Cache { root: PathBuf, bytes: Mutex<u64> }
static CACHE: OnceLock<Option<Cache>> = OnceLock::new();
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3))
}
fn field(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}
fn cache() -> Option<&'static Cache> {
    CACHE.get_or_init(|| {
        let root = PathBuf::from(std::env::var_os("WGPU_GLES_PROGRAM_CACHE_DIR")?);
        if !root.is_absolute() || root.ancestors().any(|p| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())) { return None; }
        fs::create_dir_all(&root).ok()?;
        let mut bytes = 0u64;
        for entry in fs::read_dir(&root).ok()? {
            let meta = entry.ok()?.metadata().ok()?;
            bytes = bytes.checked_add(meta.len())?;
        }
        log::info!("GL binary cache: enabled at {} ({} bytes, limit {})", root.display(), bytes, LIMIT);
        Some(Cache { root, bytes: Mutex::new(bytes) })
    }).as_ref()
}

pub(super) struct Entry { path: PathBuf, identity: Vec<u8> }
impl Entry {
    pub(super) fn new(gl: &glow::Context, stages: &[(naga::ShaderStage, String, Option<&str>)], bindings: &mut [String]) -> Option<Self> {
        let cache = cache()?;
        if unsafe { gl.get_parameter_i32(glow::NUM_PROGRAM_BINARY_FORMATS) } <= 0 { return None; }
        let mut identity = Vec::new();
        field(&mut identity, MAGIC);
        for parameter in [glow::VENDOR, glow::RENDERER, glow::VERSION, glow::SHADING_LANGUAGE_VERSION] {
            field(&mut identity, unsafe { gl.get_parameter_string(parameter) }.as_bytes());
        }
        for (stage, source, _) in stages {
            field(&mut identity, format!("{stage:?}").as_bytes());
            field(&mut identity, source.as_bytes());
        }
        bindings.sort();
        for binding in bindings { field(&mut identity, binding.as_bytes()); }
        let path = cache.root.join(format!("{:016x}.glbin", digest(&identity)));
        Some(Self { path, identity })
    }
    pub(super) fn restore(&self, gl: &glow::Context, program: glow::Program) -> bool {
        let read = || -> Option<glow::ProgramBinary> {
            let meta = fs::symlink_metadata(&self.path).ok()?;
            if !meta.is_file() || meta.len() > MAX_ENTRY { return None; }
            let data = fs::read(&self.path).ok()?;
            if data.len() < 24 || &data[..8] != MAGIC { return None; }
            let size = u32::from_le_bytes(data[8..12].try_into().ok()?) as usize;
            let format = u32::from_le_bytes(data[12..16].try_into().ok()?);
            let checksum = u64::from_le_bytes(data[16..24].try_into().ok()?);
            let end = 24usize.checked_add(size)?;
            if data.get(24..end)? != self.identity || (digest(data.get(end..)?) ^ u64::from(format)) != checksum || end == data.len() { return None; }
            Some(glow::ProgramBinary { buffer: data[end..].to_vec(), format })
        };
        let Some(binary) = read() else { return false; };
        unsafe { gl.program_binary(program, &binary) };
        if unsafe { gl.get_program_link_status(program) } {
            log::info!("GL binary cache: hit {} ({} bytes)", self.path.file_name().unwrap().to_string_lossy(), binary.buffer.len());
            true
        } else {
            // A driver can reject a previously valid binary. Normal compilation
            // below is authoritative and refreshes this entry if it succeeds.
            let error = unsafe { gl.get_error() };
            log::warn!("GL binary cache: rejected {} (GL error {error:#x}); compiling source", self.path.display());
            false
        }
    }
    pub(super) fn store(&self, gl: &glow::Context, program: glow::Program) {
        let Some(binary) = (unsafe { gl.get_program_binary(program) }) else { return; };
        if binary.buffer.is_empty() { return; }
        let mut data = Vec::new();
        data.extend_from_slice(MAGIC);
        data.extend_from_slice(&(self.identity.len() as u32).to_le_bytes());
        data.extend_from_slice(&binary.format.to_le_bytes());
        data.extend_from_slice(&(digest(&binary.buffer) ^ u64::from(binary.format)).to_le_bytes());
        data.extend_from_slice(&self.identity);
        data.extend_from_slice(&binary.buffer);
        if data.len() as u64 > MAX_ENTRY { return; }
        let Some(cache) = cache() else { return; };
        let Ok(mut bytes) = cache.bytes.lock() else { return; };
        let old = fs::symlink_metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let next = bytes.saturating_sub(old).saturating_add(data.len() as u64);
        if next > LIMIT { log::warn!("GL binary cache: size limit reached; skipping write"); return; }
        let tmp = self.path.with_extension(format!("tmp-{}", std::process::id()));
        let write = || -> std::io::Result<()> {
            let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&tmp)?;
            f.write_all(&data)?;
            f.sync_all()?;
            fs::rename(&tmp, &self.path)
        };
        match write() {
            Ok(()) => { *bytes = next; log::info!("GL binary cache: stored {} ({} binary bytes, {} total bytes)", self.path.file_name().unwrap().to_string_lossy(), binary.buffer.len(), data.len()); }
            Err(error) => { let _ = fs::remove_file(&tmp); log::warn!("GL binary cache: write skipped: {error}"); }
        }
    }
}
