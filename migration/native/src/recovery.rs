//! Checksummed, streaming two-generation recovery. Does not rasterize curve drafts.
use crate::{curve::CurveGroup, document::Document, project};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};
const LIMIT: u64 = 544 * 1024 * 1024 + 16;
#[derive(Serialize, Deserialize)]
struct Metadata {
    title: String,
    curve: Option<CurveGroup>,
}
struct DigestWriter<W> {
    inner: W,
    crc: crc32fast::Hasher,
}
impl<W: Write> Write for DigestWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.crc.update(&buf[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}
pub fn previous(path: &Path) -> PathBuf {
    path.with_extension("previous.vlyrecover")
}
pub fn checkpoint(d: &Document, path: &Path, title: &str) -> Result<(), String> {
    if !path.is_absolute() || path.extension().is_none_or(|s| s != "vlyrecover") {
        return Err("Ruta de recuperación inválida".into());
    }
    if project::encoded_size(d) > 512 * 1024 * 1024 {
        return Err("El proyecto supera el límite de recuperación".into());
    }
    let metadata = serde_json::to_vec(&Metadata {
        title: title.chars().take(256).collect(),
        curve: d.state.curve.clone(),
    })
    .map_err(|e| e.to_string())?;
    if metadata.len() > 32 * 1024 * 1024 {
        return Err("El borrador de curvas es demasiado grande".into());
    }
    let tmp = path.with_extension("vlyrecover.tmp");
    let prev = previous(path);
    let save = || -> io::Result<()> {
        let file = File::create(&tmp)?;
        let mut writer = DigestWriter {
            inner: BufWriter::with_capacity(64 * 1024, file),
            crc: crc32fast::Hasher::new(),
        };
        writer.write_all(b"VLYREC01")?;
        writer.write_all(&(metadata.len() as u32).to_le_bytes())?;
        writer.write_all(&metadata)?;
        project::write_to(d, &mut writer)?;
        let digest = writer.crc.finalize();
        writer.inner.write_all(&digest.to_le_bytes())?;
        writer.inner.flush()?;
        writer.inner.get_ref().sync_all()?;
        drop(writer.inner);
        if path.exists() {
            if prev.exists() {
                fs::remove_file(&prev)?;
            }
            fs::rename(path, &prev)?;
        }
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        if let Some(parent) = path.parent() {
            File::open(parent)?.sync_all()?;
        }
        Ok(())
    };
    save().map_err(|e| format!("No se pudo guardar la recuperación: {e}"))
}
pub fn restore(path: &Path) -> Result<(Document, String), String> {
    let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if !(40..=LIMIT).contains(&size) {
        return Err("Archivo de recuperación inválido".into());
    }
    let data = fs::read(path).map_err(|e| e.to_string())?;
    if data.get(..8) != Some(b"VLYREC01") {
        return Err("Cabecera de recuperación inválida".into());
    }
    let end = data.len() - 4;
    let checksum = u32::from_le_bytes(data[end..].try_into().unwrap());
    if crc32fast::hash(&data[..end]) != checksum {
        return Err("La copia de recuperación está incompleta o dañada".into());
    }
    let len = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
    if len > 32 * 1024 * 1024 || len > end.saturating_sub(12) {
        return Err("Metadatos de recuperación inválidos".into());
    }
    let meta: Metadata = serde_json::from_slice(&data[12..12 + len])
        .map_err(|_| "Metadatos de recuperación inválidos")?;
    if let Some(group) = &meta.curve {
        if group.lines.is_empty()
            || group.lines.len() > 128
            || group.active >= group.lines.len()
            || group.lines.iter().any(|c| {
                c.nodes.len() < 2
                    || c.nodes.len() > 4096
                    || c.nodes.iter().any(|p| {
                        !p.x.is_finite()
                            || !p.y.is_finite()
                            || p.x.abs() > 1_000_000.
                            || p.y.abs() > 1_000_000.
                            || !p.tension.is_finite()
                            || !(0.0..=1.).contains(&p.tension)
                    })
            })
        {
            return Err("Curva recuperada inválida".into());
        }
    }
    let mut document = project::decode(&data[12 + len..end])?;
    document.state.curve = meta.curve;
    Ok((document, meta.title))
}

#[derive(Clone)]
enum Job {
    Running,
    Finished(Result<(), String>),
}
fn jobs() -> &'static std::sync::Mutex<std::collections::BTreeMap<u64, Job>> {
    static JOBS: std::sync::OnceLock<std::sync::Mutex<std::collections::BTreeMap<u64, Job>>> =
        std::sync::OnceLock::new();
    JOBS.get_or_init(Default::default)
}
pub fn start(d: &Document, path: PathBuf, title: String) -> Result<u64, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static ID: AtomicU64 = AtomicU64::new(1);
    let mut pending = jobs().lock().map_err(|_| "Recuperación no disponible")?;
    if pending
        .values()
        .filter(|j| matches!(j, Job::Running))
        .count()
        >= 8
    {
        return Err("Hay demasiadas copias en proceso".into());
    }
    while pending.len() >= 32 {
        let old = pending
            .iter()
            .find_map(|(id, j)| matches!(j, Job::Finished(_)).then_some(*id));
        if let Some(id) = old {
            pending.remove(&id);
        } else {
            break;
        }
    }
    let reservation =
        crate::resources::Reservation::new(d.state_resident_bytes() + 40 * crate::resources::MIB)?;
    let id = ID.fetch_add(1, Ordering::Relaxed);
    let mut snapshot = Document::new(d.width, d.height)?;
    snapshot.state = d.state.clone();
    snapshot.project_version = d.project_version;
    pending.insert(id, Job::Running);
    drop(pending);
    if let Err(e) = std::thread::Builder::new()
        .name("velyntora-recovery".into())
        .spawn(move || {
            let _reservation = reservation;
            let outcome = checkpoint(&snapshot, &path, &title);
            if let Ok(mut pending) = jobs().lock() {
                pending.insert(id, Job::Finished(outcome));
            }
        })
    {
        if let Ok(mut pending) = jobs().lock() {
            pending.remove(&id);
        }
        return Err(e.to_string());
    }
    Ok(id)
}
pub fn status(id: u64) -> Result<bool, String> {
    let mut pending = jobs().lock().map_err(|_| "Recuperación no disponible")?;
    match pending.get(&id).cloned() {
        Some(Job::Running) => Ok(false),
        Some(Job::Finished(outcome)) => {
            pending.remove(&id);
            outcome.map(|_| true)
        }
        None => Err("Copia de recuperación desconocida".into()),
    }
}
