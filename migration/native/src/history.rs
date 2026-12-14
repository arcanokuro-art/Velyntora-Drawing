//! Session-only, bounded compressed snapshots. Anonymous temporary files are
//! reclaimed when entries/documents close, including abnormal process exits.
use crate::document::{Layer, State};
use crate::{pixels::Pixels, selection::Selection};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    sync::Arc,
};
const RAW_LIMIT: u64 = 512 * 1024 * 1024;
pub enum Entry {
    Memory(State),
    Disk(Archive),
}
pub struct Archive {
    file: File,
    pub bytes: u64,
    pub(crate) raw_bytes: u64,
}
pub fn put(w: &mut impl Write, n: u32) -> std::io::Result<()> {
    w.write_all(&n.to_le_bytes())
}
pub fn get(r: &mut impl Read) -> std::io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn blob(w: &mut impl Write, b: &[u8]) -> std::io::Result<()> {
    put(w, b.len() as u32)?;
    w.write_all(b)
}
fn read_blob(r: &mut impl Read, max: usize) -> Result<Vec<u8>, String> {
    let n = get(r).map_err(|e| e.to_string())? as usize;
    if n > max {
        return Err("Bloque de historial fuera de rango".into());
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b).map_err(|e| e.to_string())?;
    Ok(b)
}
struct Limited<W> {
    inner: W,
    used: u64,
    max: u64,
}
impl<W: Write> Write for Limited<W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        if b.len() as u64 > self.max - self.used {
            return Err(std::io::Error::other("Presupuesto de historial agotado"));
        }
        let n = self.inner.write(b)?;
        self.used += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}
impl Archive {
    pub fn save(state: &State, dir: &Path, max: u64) -> Result<Self, String> {
        let file = tempfile::tempfile_in(dir).map_err(|e| e.to_string())?;
        let limited = Limited {
            inner: file,
            used: 0,
            max,
        };
        let encoder = flate2::write::ZlibEncoder::new(limited, flate2::Compression::fast());
        let mut out = Limited {
            inner: encoder,
            used: 0,
            max: RAW_LIMIT,
        };
        let write = (|| -> std::io::Result<()> {
            out.write_all(b"VLYHST01")?;
            for n in [state.width, state.height, state.active, state.layers.len()] {
                put(&mut out, n as u32)?;
            }
            for l in &state.layers {
                blob(&mut out, l.name.as_bytes())?;
                put(&mut out, u32::from(l.visible))?;
                put(&mut out, l.opacity.to_bits())?;
                put(&mut out, l.mode)?;
                blob(&mut out, &l.extras)?;
                l.pixels.write_sparse(&mut out)?;
            }
            put(&mut out, u32::from(state.selection.is_some()))?;
            if let Some(mask) = &state.selection {
                mask.write_history(&mut out)?;
            }
            let curve = serde_json::to_vec(&state.curve).map_err(std::io::Error::other)?;
            blob(&mut out, &curve)?;
            out.write_all(b"ENDHIST1")?;
            Ok(())
        })();
        write.map_err(|e| e.to_string())?;
        let raw_bytes = out.used;
        let mut limited = out.inner.finish().map_err(|e| e.to_string())?;
        limited.flush().map_err(|e| e.to_string())?;
        Ok(Self {
            bytes: limited.used,
            raw_bytes,
            file: limited.inner,
        })
    }
    pub fn load(&mut self) -> Result<State, String> {
        self.file
            .seek(SeekFrom::Start(0))
            .map_err(|e| e.to_string())?;
        let mut input = flate2::read::ZlibDecoder::new(&mut self.file).take(RAW_LIMIT + 1);
        fn header(r: &mut impl Read) -> Result<u32, String> {
            get(r).map_err(|e| e.to_string())
        }
        let mut magic = [0; 8];
        input.read_exact(&mut magic).map_err(|e| e.to_string())?;
        if &magic != b"VLYHST01" {
            return Err("Historial dañado".into());
        }
        let w = header(&mut input)? as usize;
        let h = header(&mut input)? as usize;
        let active = header(&mut input)? as usize;
        let count = header(&mut input)? as usize;
        if w == 0 || h == 0 || w > 6000 || h > 6000 || count == 0 || count > 32 || active >= count {
            return Err("Dimensiones del historial inválidas".into());
        }
        let mut layers = Vec::with_capacity(count);
        for _ in 0..count {
            let name =
                String::from_utf8(read_blob(&mut input, 4096)?).map_err(|e| e.to_string())?;
            let visible = header(&mut input)?;
            let opacity = f32::from_bits(header(&mut input)?);
            let mode = header(&mut input)?;
            if visible > 1 || !opacity.is_finite() || !(0. ..=1.).contains(&opacity) || mode > 15 {
                return Err("Capa del historial inválida".into());
            }
            let extras = Arc::new(read_blob(&mut input, 256 * 1024 * 1024)?);
            let pixels = Pixels::read_sparse(&mut input, w, h).map_err(|e| e.to_string())?;
            layers.push(Layer {
                name,
                visible: visible == 1,
                opacity,
                mode,
                extras,
                pixels,
            });
        }
        let selection = match header(&mut input)? {
            0 => None,
            1 => Some(Selection::read_history(&mut input, w, h).map_err(|e| e.to_string())?),
            _ => return Err("Selección de historial inválida".into()),
        };
        let curve = serde_json::from_slice(&read_blob(&mut input, 8 * 1024 * 1024)?)
            .map_err(|e| e.to_string())?;
        let mut end = [0; 8];
        input.read_exact(&mut end).map_err(|e| e.to_string())?;
        if &end != b"ENDHIST1" {
            return Err("Historial incompleto".into());
        }
        let mut extra = [0; 1];
        if input.read(&mut extra).map_err(|e| e.to_string())? != 0 {
            return Err("Historial con datos sobrantes".into());
        }
        Ok(State {
            width: w,
            height: h,
            layers,
            active,
            selection,
            curve,
        })
    }
}
impl Entry {
    pub fn memory(&self) -> Option<&State> {
        match self {
            Self::Memory(s) => Some(s),
            _ => None,
        }
    }
    pub fn disk_bytes(&self) -> u64 {
        match self {
            Self::Disk(a) => a.bytes,
            _ => 0,
        }
    }
    pub fn load(&mut self) -> Result<State, String> {
        match self {
            Self::Memory(s) => Ok(s.clone()),
            Self::Disk(a) => a.load(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn damaged_archive_is_rejected_before_the_document_can_replace_its_state() {
        let dir = tempfile::tempdir().unwrap();
        let d = crate::document::Document::new(16, 16).unwrap();
        let mut a = Archive::save(&d.state, dir.path(), 1024 * 1024).unwrap();
        a.file.seek(SeekFrom::Start(0)).unwrap();
        a.file.write_all(b"broken").unwrap();
        assert!(a.load().is_err());
    }
}
