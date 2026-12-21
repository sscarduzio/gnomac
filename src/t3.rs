//! "Import from Mac T3": the T3 web app (app.t3.codes, in Mac Chrome or as its Chrome app) keeps its preferences
//! (labs, threads, composer, sidebar, fonts...) in localStorage `t3code:client-settings:v1`; T3 Code in Linux keeps
//! the same object in ~/.t3/userdata/client-settings.json. Chrome's localStorage is a LevelDB: read just that key
//! here (log files + snappy-compressed tables) and send only the settings into the machine, merged over what's there.
//! Settings stored on a T3 server (models, providers) come with the environment, not from here.
use crate::orb::Orb;
use std::path::Path;

const ORIGIN: &[u8] = b"_https://app.t3.codes\x00\x01";
const SETTINGS: &str = "t3code:client-settings:v1";
/// Browser-storage keys worth bringing (prefixes): themes, saved prompts and drafts, layout, project memory, dismissed
/// prompts. Never: sign-in (cloud-auth, Clerk), device ids, analytics, voice grants, crash markers.
const KEEP: &[&str] = &[
    "t3code:themes:",
    "t3code:theme",
    "t3code:environment-themes:",
    "t3code:typography-advanced",
    "t3code:default-theme-applied",
    "t3code:default-appearance-applied",
    "t3code:prompt-stash:",
    "t3code:composer-drafts:",
    "t3code:pull-request-review-drafts:",
    "t3code:ui-state:",
    "t3code:right-panel-state:",
    "t3code:diff-panel-state:",
    "t3code:sidebar:",
    "t3code:closed-views:",
    "t3code:usage-page-preferences:",
    "t3code:thread-details-expanded:",
    "t3code:diff-file-tree-width",
    "t3code:issue-panel-width",
    "t3code:preview-panel-width",
    "t3code:pull-request-panel-width",
    "t3code:pull-request-comment-filter:",
    "t3code:last-used-project:",
    "t3code:last-editor",
    "t3code:worktree-repository-choices:",
    "t3code:last-invoked-script-by-project",
    "t3code:github-routing:",
    "t3code:thread-search-history:",
    "t3code:last-enabled-project-grouping-mode",
    "t3code:github-star-prompt:",
    "t3code:connect-onboarding-opt-out:",
    "t3code:connect-devices-seen-through",
    "t3code:dismissed-app-modal-entries",
    "t3code:dismissed-manual-update",
    "t3code:version-mismatch-dismissals:",
    "t3code:remote-open-hint-seen",
    "t3code:desktop-welcome-sign-in-skipped:",
    "t3code:host-pressure-dismissals",
    "t3:paste-as-text",
    "chat_thread_sidebar_width",
];

fn wanted(k: &str) -> bool {
    k != SETTINGS && KEEP.iter().any(|p| k.starts_with(p))
}
/// Device-specific: left as they are in Linux.
const SKIP: &[&str] = &["voiceMicrophone", "voiceMicrophones", "browserProfiles", "browserDefaultProfileId"];

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for s in (0..64).step_by(7) {
        let x = *b.get(*i)?;
        *i += 1;
        v |= ((x & 0x7f) as u64) << s;
        if x < 0x80 {
            return Some(v);
        }
    }
    None
}

fn snappy(b: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0;
    let n = varint(b, &mut i)? as usize;
    let mut out = Vec::with_capacity(n.min(b.len() * 8)); // n comes from the file: never trust it for an allocation
    let le = |b: &[u8], i: usize, k: usize| -> Option<usize> { Some(b.get(i..i + k)?.iter().rev().fold(0, |a, &x| a << 8 | x as usize)) };
    while i < b.len() {
        let t = b[i];
        i += 1;
        let (len, off, skip) = match t & 3 {
            0 => {
                let (mut l, mut k) = ((t >> 2) as usize, 0);
                if l >= 60 {
                    k = l - 59;
                    l = le(b, i, k)?;
                }
                out.extend_from_slice(b.get(i + k..i + k + l + 1)?);
                i += k + l + 1;
                continue;
            }
            1 => (4 + ((t >> 2) & 7) as usize, (t as usize >> 5) << 8 | *b.get(i)? as usize, 1),
            2 => ((t >> 2) as usize + 1, le(b, i, 2)?, 2),
            _ => ((t >> 2) as usize + 1, le(b, i, 4)?, 4),
        };
        i += skip;
        if off == 0 || off > out.len() {
            return None;
        }
        for _ in 0..len {
            out.push(out[out.len() - off]);
        }
    }
    (out.len() == n).then_some(out)
}

/// Per key of the origin: (sequence, value; None = deleted), the newest one seen.
type Hit = std::collections::HashMap<String, (u64, Option<Vec<u8>>)>;

fn keep(best: &mut Hit, key: &[u8], seq: u64, v: Option<Vec<u8>>) {
    let Some(k) = key.strip_prefix(ORIGIN) else { return };
    let k = String::from_utf8_lossy(k).into_owned();
    if best.get(&k).is_none_or(|(s, _)| seq > *s) {
        best.insert(k, (seq, v));
    }
}

/// A .log file: 32 KiB blocks of fragments forming write batches.
fn scan_log(d: &[u8], best: &mut Hit) {
    let (mut batch, mut pos) = (Vec::new(), 0);
    while pos + 7 <= d.len() {
        let room = 32768 - pos % 32768;
        if room < 7 {
            pos += room;
            continue;
        }
        let len = u16::from_le_bytes([d[pos + 4], d[pos + 5]]) as usize;
        let kind = d[pos + 6];
        let Some(frag) = d.get(pos + 7..pos + 7 + len) else { break };
        pos += 7 + len;
        match kind {
            1 => batch = frag.to_vec(),
            2 => {
                batch = frag.to_vec();
                continue;
            }
            3 => {
                batch.extend_from_slice(frag);
                continue;
            }
            4 => batch.extend_from_slice(frag),
            _ => continue,
        }
        scan_batch(&batch, best);
    }
}

fn scan_batch(b: &[u8], best: &mut Hit) -> Option<()> {
    let seq = u64::from_le_bytes(b.get(..8)?.try_into().ok()?);
    let count = u32::from_le_bytes(b.get(8..12)?.try_into().ok()?);
    let mut i = 12;
    for n in 0..count as u64 {
        let tag = *b.get(i)?;
        i += 1;
        let kl = varint(b, &mut i)? as usize;
        let key = b.get(i..i + kl)?;
        i += kl;
        let val = if tag == 1 {
            let vl = varint(b, &mut i)? as usize;
            i += vl;
            Some(b.get(i - vl..i)?.to_vec())
        } else {
            None
        };
        keep(best, key, seq + n, val);
    }
    Some(())
}

/// The block a handle (two varints: offset, size) points to; a 5-byte trailer follows it (type, CRC).
fn block(d: &[u8], h: &[u8]) -> Option<Vec<u8>> {
    let mut i = 0;
    let (off, size) = (varint(h, &mut i)? as usize, varint(h, &mut i)? as usize);
    let raw = d.get(off..off + size)?;
    match d.get(off + size)? {
        0 => Some(raw.to_vec()),
        1 => snappy(raw),
        _ => None,
    }
}

/// Entries (key, value) of a table block, prefix-compressed.
fn entries(b: &[u8]) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut out = vec![];
    let Some(n) = b.len().checked_sub(4).map(|e| u32::from_le_bytes(b[e..].try_into().unwrap()) as usize) else { return out };
    let end = b.len().saturating_sub(4 + 4 * n);
    let (mut i, mut key) = (0, Vec::new());
    while i < end {
        let (Some(sh), Some(ns), Some(vl)) = (varint(b, &mut i), varint(b, &mut i), varint(b, &mut i)) else { break };
        let (sh, ns, vl) = (sh as usize, ns as usize, vl as usize);
        let (Some(k), Some(v)) = (b.get(i..i + ns), b.get(i + ns..i + ns + vl)) else { break };
        key.truncate(sh);
        key.extend_from_slice(k);
        out.push((key.clone(), v.to_vec()));
        i += ns + vl;
    }
    out
}

/// A .ldb table: footer (metaindex and index handles) -> index block -> data blocks; keys end in 8 bytes of
/// (sequence << 8 | type), type 1 = value, 0 = deletion.
fn scan_table(d: &[u8], best: &mut Hit) -> Option<()> {
    let foot = d.get(d.len().checked_sub(48)?..)?;
    let mut i = 0;
    let _metaindex = (varint(foot, &mut i)?, varint(foot, &mut i)?);
    for (_, handle) in entries(&block(d, &foot[i..])?) {
        for (k, v) in entries(&block(d, &handle)?) {
            if k.len() >= 8 {
                let tag = u64::from_le_bytes(k[k.len() - 8..].try_into().ok()?);
                keep(best, &k[..k.len() - 8], tag >> 8, (tag & 0xff == 1).then_some(v));
            }
        }
    }
    Some(())
}

/// Chrome's localStorage value: 0x01 + Latin-1, or 0x00 + UTF-16LE.
fn text(v: &[u8]) -> Option<String> {
    match v.split_first()? {
        (1, r) => Some(r.iter().map(|&c| c as char).collect()),
        (0, r) => String::from_utf16(&r.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<_>>()).ok(),
        _ => None,
    }
}

type Kv = Vec<(String, String)>;
type Json = serde_json::Map<String, serde_json::Value>;

/// The T3 keys in one LevelDB folder (key -> text), and when that folder last changed.
fn read_db(dir: &Path) -> Result<Option<(std::time::SystemTime, Kv)>, String> {
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => return Err(crate::chrome::BLOCKED.into()),
        Err(e) => return Err(e.to_string()),
    };
    let (mut best, mut newest) = (Hit::new(), std::time::UNIX_EPOCH);
    for e in rd.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
        if ext != "log" && ext != "ldb" {
            continue;
        }
        let Ok(d) = std::fs::read(&p) else { continue };
        newest = newest.max(e.metadata().and_then(|m| m.modified()).unwrap_or(newest));
        if ext == "log" {
            scan_log(&d, &mut best)
        } else {
            let _ = scan_table(&d, &mut best);
        }
    }
    let kv: Vec<_> = best.into_iter().filter_map(|(k, (_, v))| Some((k, text(&v?)?))).collect();
    Ok(kv.iter().any(|(k, _)| k == SETTINGS).then_some((newest, kv)))
}

/// From the Mac Chrome profile used for T3 most recently: the settings object, and the other keys worth keeping.
pub fn find() -> Result<(Json, Json), String> {
    let mut found = None;
    for (dir, _) in crate::chrome::profiles()? {
        if let Some((t, kv)) = read_db(&crate::chrome::profile_dir(&dir).join("Local Storage/leveldb"))?
            && found.as_ref().is_none_or(|(ft, _)| t > *ft)
        {
            found = Some((t, kv));
        }
    }
    let (_, kv) = found.ok_or("no T3 settings in Mac Chrome: open app.t3.codes there once")?;
    let mut settings = serde_json::Map::new();
    let mut storage = serde_json::Map::new();
    for (k, v) in kv {
        if k == SETTINGS {
            settings = serde_json::from_str(&v).map_err(|e| format!("T3 settings: {e}"))?;
            settings.retain(|k, _| !SKIP.contains(&k.as_str()));
        } else if wanted(&k) {
            storage.insert(k, v.into());
        }
    }
    Ok((settings, storage))
}

const GUEST: &str = include_str!("../guest/t3-import.py");

/// Settings into client-settings.json (merged; old file kept), the rest into T3's own browser storage.
pub fn import(o: &Orb, machine: &str) -> Result<String, String> {
    let (settings, storage) = find()?;
    let (n, m) = (settings.len(), storage.len());
    let input = serde_json::json!({ "settings": settings, "storage": storage }).to_string();
    let out = o.python(machine, GUEST, input.as_bytes())?;
    Ok(format!("{n} T3 settings and {m} saved items ({})", out.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_and_values() {
        // one batch: put KEY = 0x01 + Latin-1 JSON, at sequence 7
        let val = [&[1u8][..], br#"{"labsWarningAccepted":true}"#].concat();
        let mut batch = 7u64.to_le_bytes().to_vec();
        batch.extend(1u32.to_le_bytes());
        batch.push(1);
        let key = [ORIGIN, SETTINGS.as_bytes()].concat();
        batch.push(key.len() as u8);
        batch.extend(&key);
        batch.push(val.len() as u8);
        batch.extend(&val);
        let mut log = vec![0, 0, 0, 0];
        log.extend((batch.len() as u16).to_le_bytes());
        log.push(1);
        log.extend(&batch);
        let mut best = Hit::new();
        scan_log(&log, &mut best);
        let (seq, v) = best.remove(SETTINGS).unwrap();
        assert_eq!(seq, 7);
        assert_eq!(text(&v.unwrap()).unwrap(), r#"{"labsWarningAccepted":true}"#);
        assert_eq!(text(&[0, b'h', 0, b'i', 0]).unwrap(), "hi");
        assert!(wanted("t3code:prompt-stash:v2") && wanted("t3code:theme") && !wanted("t3code:cloud-auth") && !wanted(SETTINGS));
    }

    #[test]
    fn snappy_decodes() {
        // "abcabcabcabc": literal "abc", then copy len 9 offset 3
        assert_eq!(snappy(&[12, 0x08, b'a', b'b', b'c', (9 - 4) << 2 | 1, 3]).unwrap(), b"abcabcabcabc");
    }
}
