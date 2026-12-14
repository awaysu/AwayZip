//! ISO 光碟映像（唯讀）：UDF（Windows 安裝光碟、DVD）優先，其次 Joliet，最後 ISO 9660。

use crate::i18n::tr;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::Ordering;

use chrono::NaiveDateTime;

use super::*;

const SECTOR: u64 = 2048;

#[derive(Clone, Debug)]
enum Extent {
    /// (檔案中的位元組位置, 長度)
    Data(u64, u64),
    /// 已配置但未寫入，內容為 0
    Zero(u64),
    /// 資料直接存放在 File Entry 內
    Embedded(Vec<u8>),
}

#[derive(Clone, Debug)]
struct Node {
    path: String,
    is_dir: bool,
    size: u64,
    mtime: Option<NaiveDateTime>,
    extents: Vec<Extent>,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}

fn bad(msg: &str) -> ArcError {
    ArcError::Other(trf!("ISO 格式錯誤：{msg}", "Invalid ISO image: {msg}"))
}

fn read_at(f: &mut File, off: u64, len: usize) -> ArcResult<Vec<u8>> {
    f.seek(SeekFrom::Start(off))?;
    let mut buf = vec![0u8; len];
    f.read_exact(&mut buf)?;
    Ok(buf)
}

fn read_sector(f: &mut File, lba: u64) -> ArcResult<Vec<u8>> {
    read_at(f, lba * SECTOR, SECTOR as usize)
}

fn read_extents(f: &mut File, extents: &[Extent], limit: u64) -> ArcResult<Vec<u8>> {
    let mut out = Vec::new();
    for e in extents {
        if out.len() as u64 >= limit {
            break;
        }
        let remain = limit - out.len() as u64;
        match e {
            Extent::Data(off, len) => out.extend(read_at(f, *off, (*len).min(remain) as usize)?),
            Extent::Zero(len) => out.resize(out.len() + (*len).min(remain) as usize, 0),
            Extent::Embedded(d) => out.extend_from_slice(&d[..(d.len() as u64).min(remain) as usize]),
        }
    }
    Ok(out)
}

fn utc_offset_to_local(t: NaiveDateTime, offset_minutes: i64) -> NaiveDateTime {
    let utc = t - chrono::Duration::minutes(offset_minutes);
    chrono::DateTime::<chrono::Utc>::from_naive_utc_and_offset(utc, chrono::Utc)
        .with_timezone(&chrono::Local)
        .naive_local()
}

// ---------------------------------------------------------------------------
// ISO 9660 / Joliet
// ---------------------------------------------------------------------------

fn iso_date(b: &[u8]) -> Option<NaiveDateTime> {
    let t = chrono::NaiveDate::from_ymd_opt(1900 + b[0] as i32, b[1] as u32, b[2] as u32)?
        .and_hms_opt(b[3] as u32, b[4] as u32, b[5] as u32)?;
    Some(utc_offset_to_local(t, b[6] as i8 as i64 * 15))
}

fn iso_name(raw: &[u8], joliet: bool) -> String {
    let mut s = if joliet {
        let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(raw).into_owned()
    };
    if let Some(i) = s.rfind(';') {
        s.truncate(i);
    }
    if !joliet && s.ends_with('.') {
        s.pop();
    }
    s
}

fn iso_walk(
    f: &mut File,
    lba: u64,
    len: u64,
    prefix: &str,
    joliet: bool,
    seen: &mut HashSet<u64>,
    out: &mut Vec<Node>,
    depth: usize,
) -> ArcResult<()> {
    if depth > 64 || !seen.insert(lba) || len > 64 * 1024 * 1024 {
        return Ok(());
    }
    let data = read_at(f, lba * SECTOR, len as usize)?;
    let mut pos = 0usize;
    let mut subdirs = Vec::new();
    let mut pending_multi: Option<usize> = None;
    while pos < data.len() {
        let rl = data[pos] as usize;
        if rl == 0 {
            // 這個磁區剩下的空間是填補，跳到下一個磁區
            pos = (pos / SECTOR as usize + 1) * SECTOR as usize;
            continue;
        }
        if pos + rl > data.len() || rl < 34 {
            break;
        }
        let r = &data[pos..pos + rl];
        pos += rl;
        let ext = u32le(r, 2) as u64;
        let size = u32le(r, 10) as u64;
        let flags = r[25];
        let nl = r[32] as usize;
        if 33 + nl > r.len() {
            continue;
        }
        let raw = &r[33..33 + nl];
        if nl == 1 && (raw[0] == 0 || raw[0] == 1) {
            continue;
        }
        let name = iso_name(raw, joliet);
        if name.is_empty() {
            continue;
        }
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let is_dir = flags & 0x02 != 0;
        // 多段（>4GB）檔案：同名紀錄連續出現，把區段接起來
        if let Some(i) = pending_multi
            && out[i].path == path
        {
            out[i].size += size;
            out[i].extents.push(Extent::Data(ext * SECTOR, size));
            pending_multi = (flags & 0x80 != 0).then_some(i);
            continue;
        }
        out.push(Node {
            path: path.clone(),
            is_dir,
            size: if is_dir { 0 } else { size },
            mtime: iso_date(&r[18..25]),
            extents: if is_dir { vec![] } else { vec![Extent::Data(ext * SECTOR, size)] },
        });
        pending_multi = (flags & 0x80 != 0).then_some(out.len() - 1);
        if is_dir {
            subdirs.push((ext, size, path));
        }
    }
    for (ext, size, path) in subdirs {
        iso_walk(f, ext, size, &path, joliet, seen, out, depth + 1)?;
    }
    Ok(())
}

fn read_iso9660(f: &mut File) -> ArcResult<Vec<Node>> {
    let mut primary: Option<(u64, u64)> = None;
    let mut joliet: Option<(u64, u64)> = None;
    for s in 16..64 {
        let Ok(b) = read_sector(f, s) else { break };
        if &b[1..6] != b"CD001" {
            break;
        }
        let root = &b[156..190];
        let loc = (u32le(root, 2) as u64, u32le(root, 10) as u64);
        match b[0] {
            1 => primary = Some(loc),
            2 if matches!(&b[88..91], b"%/@" | b"%/C" | b"%/E") => joliet = Some(loc),
            255 => break,
            _ => {}
        }
    }
    let (root, is_joliet) = match (joliet, primary) {
        (Some(j), _) => (j, true),
        (None, Some(p)) => (p, false),
        _ => return Err(bad(tr("找不到 ISO 9660 磁碟區描述", "ISO 9660 volume descriptor not found"))),
    };
    let mut out = Vec::new();
    iso_walk(f, root.0, root.1, "", is_joliet, &mut HashSet::new(), &mut out, 0)?;
    Ok(out)
}

// ---------------------------------------------------------------------------
// UDF
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum PartMap {
    /// 實體分割區：起始磁區
    Physical(u64),
    /// UDF 2.50 的 metadata 分割區：metadata 檔案的區段（以實體位元組位置表示）
    Metadata(Vec<(u64, u64)>),
}

struct Udf {
    bs: u64,
    maps: Vec<PartMap>,
}

impl Udf {
    /// 邏輯區塊 → 檔案中的位元組位置
    fn addr(&self, partref: u16, lbn: u32) -> Option<u64> {
        match self.maps.get(partref as usize)? {
            PartMap::Physical(start) => Some((start + lbn as u64) * self.bs),
            PartMap::Metadata(extents) => {
                let mut off = lbn as u64 * self.bs;
                for (pos, len) in extents {
                    if off < *len {
                        return Some(pos + off);
                    }
                    off -= len;
                }
                None
            }
        }
    }
}

fn udf_ts(b: &[u8]) -> Option<NaiveDateTime> {
    let tt = u16le(b, 0);
    let year = i16::from_le_bytes([b[2], b[3]]) as i32;
    let t = chrono::NaiveDate::from_ymd_opt(year, b[4] as u32, b[5] as u32)?
        .and_hms_opt(b[6] as u32, b[7] as u32, b[8] as u32)?;
    let mut tz = (tt & 0x0FFF) as i16;
    if tz & 0x0800 != 0 {
        tz -= 0x1000;
    }
    if (tt >> 12) == 1 && tz != -2047 {
        Some(utc_offset_to_local(t, tz as i64))
    } else {
        Some(t)
    }
}

fn udf_name(raw: &[u8]) -> String {
    if raw.is_empty() {
        return String::new();
    }
    match raw[0] {
        16 | 255 => {
            let units: Vec<u16> = raw[1..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            String::from_utf16_lossy(&units)
        }
        _ => raw[1..].iter().map(|&c| c as char).collect(),
    }
}

/// 讀 File Entry / Extended File Entry，回傳（是否資料夾、大小、修改時間、區段）。
fn udf_fe(
    f: &mut File,
    udf: &Udf,
    partref: u16,
    lbn: u32,
) -> ArcResult<Option<(bool, u64, Option<NaiveDateTime>, Vec<Extent>)>> {
    let Some(addr) = udf.addr(partref, lbn) else { return Ok(None) };
    let b = read_at(f, addr, udf.bs as usize)?;
    let tag = u16le(&b, 0);
    let (mtime_off, lea_off, ad_start) = match tag {
        261 => (84, 168, 176),
        266 => (92, 208, 216),
        _ => return Ok(None),
    };
    let file_type = b[27];
    let ad_type = u16le(&b, 34) & 7;
    let info_len = u64le(&b, 56);
    let l_ea = u32le(&b, lea_off) as usize;
    let l_ad = u32le(&b, lea_off + 4) as usize;
    let start = ad_start + l_ea;
    if start + l_ad > b.len() {
        return Ok(None);
    }
    let ads = &b[start..start + l_ad];
    let mut extents = Vec::new();
    match ad_type {
        0 => {
            for c in ads.chunks_exact(8) {
                let raw_len = u32le(c, 0);
                let len = (raw_len & 0x3FFF_FFFF) as u64;
                let typ = raw_len >> 30;
                if len == 0 {
                    break;
                }
                match typ {
                    0 => match udf.addr(partref, u32le(c, 4)) {
                        Some(a) => extents.push(Extent::Data(a, len)),
                        None => return Ok(None),
                    },
                    1 | 2 => extents.push(Extent::Zero(len)),
                    _ => break, // 延續區段（極少見），略過
                }
            }
        }
        1 => {
            for c in ads.chunks_exact(16) {
                let raw_len = u32le(c, 0);
                let len = (raw_len & 0x3FFF_FFFF) as u64;
                let typ = raw_len >> 30;
                if len == 0 {
                    break;
                }
                match typ {
                    0 => match udf.addr(u16le(c, 8), u32le(c, 4)) {
                        Some(a) => extents.push(Extent::Data(a, len)),
                        None => return Ok(None),
                    },
                    1 | 2 => extents.push(Extent::Zero(len)),
                    _ => break,
                }
            }
        }
        3 => extents.push(Extent::Embedded(ads.to_vec())),
        _ => return Ok(None),
    }
    Ok(Some((file_type == 4, info_len, udf_ts(&b[mtime_off..mtime_off + 12]), extents)))
}

#[allow(clippy::too_many_arguments)]
fn udf_walk(
    f: &mut File,
    udf: &Udf,
    extents: &[Extent],
    size: u64,
    prefix: &str,
    seen: &mut HashSet<(u16, u32)>,
    out: &mut Vec<Node>,
    depth: usize,
) -> ArcResult<()> {
    if depth > 64 || size > 64 * 1024 * 1024 {
        return Ok(());
    }
    let data = read_extents(f, extents, size)?;
    let mut pos = 0usize;
    let mut subdirs = Vec::new();
    while pos + 38 <= data.len() {
        let d = &data[pos..];
        if u16le(d, 0) != 257 {
            break;
        }
        let chars = d[18];
        let l_fi = d[19] as usize;
        let icb_lbn = u32le(d, 24);
        let icb_part = u16le(d, 28);
        let l_iu = u16le(d, 36) as usize;
        let total = (38 + l_iu + l_fi + 3) & !3;
        if pos + 38 + l_iu + l_fi > data.len() {
            break;
        }
        pos += total;
        if chars & 0x08 != 0 || chars & 0x04 != 0 {
            continue; // 上層目錄或已刪除
        }
        let name = udf_name(&d[38 + l_iu..38 + l_iu + l_fi]);
        if name.is_empty() {
            continue;
        }
        let path = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
        let Some((is_dir, len, mtime, ext)) = udf_fe(f, udf, icb_part, icb_lbn)? else { continue };
        let is_dir = is_dir || chars & 0x02 != 0;
        if is_dir {
            if seen.insert((icb_part, icb_lbn)) {
                subdirs.push((ext.clone(), len, path.clone()));
            }
            out.push(Node { path, is_dir: true, size: 0, mtime, extents: vec![] });
        } else {
            out.push(Node { path, is_dir: false, size: len, mtime, extents: ext });
        }
    }
    for (ext, len, path) in subdirs {
        udf_walk(f, udf, &ext, len, &path, seen, out, depth + 1)?;
    }
    Ok(())
}

fn has_udf(f: &mut File) -> bool {
    for s in 16..48 {
        let Ok(b) = read_sector(f, s) else { return false };
        match &b[1..6] {
            b"NSR02" | b"NSR03" => return true,
            b"BEA01" | b"CD001" | b"CDW02" | b"BOOT2" | b"TEA01" => {}
            _ => return false,
        }
    }
    false
}

fn read_udf(f: &mut File) -> ArcResult<Vec<Node>> {
    let avdp = read_sector(f, 256)?;
    if u16le(&avdp, 0) != 2 {
        return Err(bad(tr("找不到 UDF 錨點", "UDF anchor not found")));
    }
    let vds_len = u32le(&avdp, 16) as u64;
    let vds_loc = u32le(&avdp, 20) as u64;

    let mut partitions: Vec<(u16, u64)> = Vec::new(); // (分割區編號, 起始磁區)
    let mut lvd: Option<Vec<u8>> = None;
    for i in 0..(vds_len / SECTOR).min(64) {
        let b = read_sector(f, vds_loc + i)?;
        match u16le(&b, 0) {
            5 => partitions.push((u16le(&b, 22), u32le(&b, 188) as u64)),
            6 => lvd = Some(b),
            8 => break,
            _ => {}
        }
    }
    let lvd = lvd.ok_or_else(|| bad(tr("找不到 UDF 邏輯磁碟區", "UDF logical volume not found")))?;
    let bs = u32le(&lvd, 212) as u64;
    if !(512..=65536).contains(&bs) {
        return Err(bad(tr("UDF 區塊大小不正確", "Invalid UDF block size")));
    }
    let fsd_lbn = u32le(&lvd, 252);
    let fsd_part = u16le(&lvd, 256);
    let n_maps = u32le(&lvd, 268) as usize;
    let part_start = |num: u16| partitions.iter().find(|p| p.0 == num).map(|p| p.1);

    // 先建立實體分割區對照，metadata 分割區之後再補
    let mut maps = Vec::new();
    let mut meta_pending = Vec::new();
    let mut off = 440;
    for idx in 0..n_maps {
        if off + 2 > lvd.len() {
            break;
        }
        let typ = lvd[off];
        let len = lvd[off + 1] as usize;
        if len == 0 {
            break;
        }
        match typ {
            1 => {
                let num = u16le(&lvd, off + 4);
                maps.push(PartMap::Physical(part_start(num).unwrap_or(0)));
            }
            2 => {
                let ident = &lvd[off + 5..off + 28];
                let num = u16le(&lvd, off + 38);
                let start = part_start(num).unwrap_or(0);
                if ident.starts_with(b"*UDF Metadata Partition") {
                    let meta_file_lbn = u32le(&lvd, off + 40);
                    meta_pending.push((idx, start, meta_file_lbn));
                }
                // 其他類型（Sparable、VAT）以實體分割區近似處理
                maps.push(PartMap::Physical(start));
            }
            _ => maps.push(PartMap::Physical(0)),
        }
        off += len;
    }
    let mut udf = Udf { bs, maps };
    for (idx, start, lbn) in meta_pending {
        // metadata 檔案本身位於實體分割區
        let tmp = Udf { bs, maps: vec![PartMap::Physical(start)] };
        if let Some((_, _, _, ext)) = udf_fe(f, &tmp, 0, lbn)? {
            let list = ext
                .into_iter()
                .filter_map(|e| if let Extent::Data(p, l) = e { Some((p, l)) } else { None })
                .collect();
            udf.maps[idx] = PartMap::Metadata(list);
        }
    }

    let fsd_addr = udf.addr(fsd_part, fsd_lbn).ok_or_else(|| bad(tr("UDF 檔案集描述位置錯誤", "Invalid UDF file set descriptor location")))?;
    let fsd = read_at(f, fsd_addr, bs as usize)?;
    if u16le(&fsd, 0) != 256 {
        return Err(bad(tr("找不到 UDF 檔案集描述", "UDF file set descriptor not found")));
    }
    let root_lbn = u32le(&fsd, 404);
    let root_part = u16le(&fsd, 408);
    let (_, root_len, _, root_ext) = udf_fe(f, &udf, root_part, root_lbn)?.ok_or_else(|| bad(tr("UDF 根目錄錯誤", "Invalid UDF root directory")))?;
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    seen.insert((root_part, root_lbn));
    udf_walk(f, &udf, &root_ext, root_len, "", &mut seen, &mut out, 0)?;
    Ok(out)
}

fn read_tree(path: &Path) -> ArcResult<Vec<Node>> {
    let mut f = File::open(path)?;
    if has_udf(&mut f)
        && let Ok(nodes) = read_udf(&mut f)
        && !nodes.is_empty()
    {
        return Ok(nodes);
    }
    read_iso9660(&mut f)
}

// ---------------------------------------------------------------------------

pub fn list(path: &Path) -> ArcResult<Vec<Entry>> {
    Ok(read_tree(path)?
        .into_iter()
        .map(|n| Entry { path: n.path, is_dir: n.is_dir, size: n.size, modified: n.mtime, encrypted: false })
        .collect())
}

fn copy_node(f: &mut File, node: &Node, w: &mut dyn Write, progress: &Progress) -> ArcResult<()> {
    let mut remain = node.size;
    let mut buf = vec![0u8; 1 << 20];
    for e in &node.extents {
        if remain == 0 {
            break;
        }
        match e {
            Extent::Data(off, len) => {
                f.seek(SeekFrom::Start(*off))?;
                let mut left = (*len).min(remain);
                while left > 0 {
                    progress.check()?;
                    let n = (left as usize).min(buf.len());
                    f.read_exact(&mut buf[..n])?;
                    w.write_all(&buf[..n])?;
                    progress.add(n as u64);
                    left -= n as u64;
                    remain -= n as u64;
                }
            }
            Extent::Zero(len) => {
                let n = (*len).min(remain);
                io::copy(&mut io::repeat(0).take(n), w)?;
                progress.add(n);
                remain -= n;
            }
            Extent::Embedded(d) => {
                let n = (d.len() as u64).min(remain) as usize;
                w.write_all(&d[..n])?;
                progress.add(n as u64);
                remain -= n as u64;
            }
        }
    }
    Ok(())
}

pub fn extract(path: &Path, opts: &ExtractOptions, progress: &Progress) -> ArcResult<()> {
    let nodes = read_tree(path)?;
    let mut f = File::open(path)?;
    let total = nodes.iter().filter(|n| !n.is_dir && opts.selection.matches(&n.path)).map(|n| n.size).sum();
    progress.total.store(total, Ordering::Relaxed);
    for n in &nodes {
        progress.check()?;
        let Some(target) = opts.selection.target(opts.dest, &n.path) else { continue };
        if n.is_dir {
            fs::create_dir_all(&target)?;
            continue;
        }
        progress.set_current(target.display().to_string());
        let Some(target) = prepare_file(&target, opts.overwrite, progress)? else {
            progress.add(n.size);
            continue;
        };
        let mut w = BufWriter::new(File::create(&target)?);
        let r = copy_node(&mut f, n, &mut w, progress).and_then(|_| w.flush().map_err(Into::into));
        drop(w);
        if let Err(e) = r {
            let _ = fs::remove_file(&target);
            return Err(e);
        }
        set_mtime(&target, n.mtime);
    }
    Ok(())
}

pub fn test(path: &Path, progress: &Progress) -> ArcResult<usize> {
    let nodes = read_tree(path)?;
    let mut f = File::open(path)?;
    progress.total.store(nodes.iter().map(|n| n.size).sum(), Ordering::Relaxed);
    let mut count = 0;
    for n in nodes.iter().filter(|n| !n.is_dir) {
        progress.set_current(n.path.clone());
        copy_node(&mut f, n, &mut io::sink(), progress).map_err(|e| match e {
            ArcError::Other(m) => ArcError::Other(format!("{}：{m}", n.path)),
            o => o,
        })?;
        count += 1;
    }
    Ok(count)
}
