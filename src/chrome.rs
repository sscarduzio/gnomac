//! "Import from Mac Chrome": copies a Mac Chrome profile's logins (cookies, saved passwords), bookmarks and history
//! into Linux Chrome's Default profile. Mac Chrome encrypts secrets with a key from the Keychain; Linux Chrome reads
//! "v10" secrets with its fixed built-in key. So each secret is decrypted with the Mac key and re-encrypted with the
//! Linux one, in memory, and sent to the machine over ssh's stdin; nothing decrypted touches the disk on the Mac.
use crate::vm::Vm;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const GUEST: &str = include_str!("../guest/chrome-import.py");
/// The cookies of Google's own sites (SQL over Chrome's cookies table), and Google's sign-in cookies wherever they are.
/// They never leave the Mac: Google ends a sign-in that shows up on a second system, on the Mac too. Linux Chrome's own
/// are kept by an import (guest/chrome-import.py).
const GOOGLE: &str = "(EXISTS (SELECT 1 FROM (SELECT 'google' AS site UNION VALUES ('google.__'), ('google.___'), ('google.co.__'), \
    ('google.com.__'), ('youtube.com'), ('youtube-nocookie.com'), ('youtubekids.com'), ('youtu.be'), ('gmail.com'), ('googlemail.com'), \
    ('googleusercontent.com'), ('googleapis.com'), ('googlesource.com'), ('withgoogle.com'), ('blogger.com'), ('android.com'), \
    ('chrome.com')) WHERE '.' || ltrim(host_key, '.') LIKE '%.' || site) \
    OR name GLOB '__Secure-[0-9]PSID*' OR name GLOB '__Secure-[0-9]PAPISID' OR name GLOB '__Host-[0-9]PLSID' \
    OR name IN ('LSID', 'SAPISID', '__Secure-OSID'))";
/// Said before the import and with its result.
pub const GOOGLE_NOTE: &str = "Google accounts are not copied: sign in once in Linux.";
/// File, table, column of each encrypted store.
const SECRET: &[(&str, &str, &str)] = &[("Cookies", "cookies", "encrypted_value"), ("Login Data", "logins", "password_value")];

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: *const c_void;
    static kSecClassGenericPassword: *const c_void;
    static kSecAttrService: *const c_void;
    static kSecReturnData: *const c_void;
    fn SecItemCopyMatching(query: *const c_void, result: *mut *const c_void) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: *const c_void;
    static kCFTypeDictionaryKeyCallBacks: c_void;
    static kCFTypeDictionaryValueCallBacks: c_void;
    fn CFDictionaryCreate(a: *const c_void, k: *const *const c_void, v: *const *const c_void, n: isize, kc: *const c_void, vc: *const c_void) -> *const c_void;
    fn CFStringCreateWithBytes(a: *const c_void, b: *const u8, n: isize, enc: u32, ext: bool) -> *const c_void;
    fn CFDataGetBytePtr(d: *const c_void) -> *const u8;
    fn CFDataGetLength(d: *const c_void) -> isize;
    fn CFRelease(o: *const c_void);
}
// CommonCrypto, part of libSystem
unsafe extern "C" {
    fn CCKeyDerivationPBKDF(
        alg: u32,
        pw: *const u8,
        pw_len: usize,
        salt: *const u8,
        salt_len: usize,
        prf: u32,
        rounds: u32,
        out: *mut u8,
        out_len: usize,
    ) -> i32;
    fn CCCrypt(
        op: u32,
        alg: u32,
        opts: u32,
        key: *const u8,
        key_len: usize,
        iv: *const u8,
        data: *const u8,
        len: usize,
        out: *mut u8,
        avail: usize,
        moved: *mut usize,
    ) -> i32;
}

type Key = [u8; 16];

fn derive(password: &[u8], rounds: u32) -> Result<Key, String> {
    let mut k = [0u8; 16];
    // kCCPBKDF2 = 2, kCCPRFHmacAlgSHA1 = 1
    let r = unsafe { CCKeyDerivationPBKDF(2, password.as_ptr(), password.len(), b"saltysalt".as_ptr(), 9, 1, rounds, k.as_mut_ptr(), 16) };
    if r != 0 {
        return Err(format!("key derivation failed (CommonCrypto {r})"));
    }
    Ok(k)
}

/// AES-128-CBC, PKCS7, IV of 16 spaces: Chrome's os_crypt on both systems.
fn aes(decrypt: bool, key: &Key, data: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![0u8; data.len() + 16];
    let mut n = 0;
    let r = unsafe { CCCrypt(decrypt as u32, 0, 1, key.as_ptr(), 16, [b' '; 16].as_ptr(), data.as_ptr(), data.len(), out.as_mut_ptr(), out.len(), &mut n) };
    (r == 0).then(|| {
        out.truncate(n);
        out
    })
}

/// A Mac "v10" secret as Linux Chrome's "v10" (its built-in key). None if it isn't one or doesn't decrypt.
fn transcode(mac: &Key, linux: &Key, blob: &[u8]) -> Option<Vec<u8>> {
    let plain = aes(true, mac, blob.strip_prefix(b"v10")?)?;
    Some([b"v10".as_slice(), &aes(false, linux, &plain)?].concat())
}

/// The "Chrome Safe Storage" password. macOS asks the user first, in its own Keychain prompt.
fn keychain_password() -> Result<Vec<u8>, String> {
    keychain("Chrome Safe Storage").map_err(|e| if e.starts_with("nothing") { "no Chrome key in the Keychain: has Chrome run on this Mac?".into() } else { e })
}

/// A generic Keychain password by service name. macOS asks the user first, in its own Keychain prompt.
pub fn keychain(service: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let svc = CFStringCreateWithBytes(std::ptr::null(), service.as_ptr(), service.len() as isize, 0x0800_0100, false);
        let keys = [kSecClass, kSecAttrService, kSecReturnData];
        let vals = [kSecClassGenericPassword, svc, kCFBooleanTrue];
        let q = CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), vals.as_ptr(), 3, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
        let mut out = std::ptr::null();
        let r = SecItemCopyMatching(q, &mut out);
        CFRelease(q);
        CFRelease(svc);
        if r != 0 || out.is_null() {
            return Err(match r {
                -128 => "the Keychain request was declined".into(),
                -25300 => format!("nothing called \"{service}\" in the Keychain"),
                _ => format!("Keychain error {r}"),
            });
        }
        let v = std::slice::from_raw_parts(CFDataGetBytePtr(out), CFDataGetLength(out) as usize).to_vec();
        CFRelease(out);
        Ok(v)
    }
}

/// A Mac Chrome profile's folder, e.g. "Default" or "Profile 1".
pub fn profile_dir(dir: &str) -> PathBuf {
    chrome_dir().join(dir)
}

pub fn chrome_dir() -> PathBuf {
    std::env::var_os("GNOMAC_CHROME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(crate::app::mac_home()).join("Library/Application Support/Google/Chrome"))
}

/// (folder, name) of each Mac Chrome profile, from Chrome's Local State. Empty when Chrome was never run here.
pub fn profiles() -> Result<Vec<(String, String)>, String> {
    let state = mac_read(std::fs::read_to_string(chrome_dir().join("Local State")))?.unwrap_or_default();
    let v: serde_json::Value = serde_json::from_str(&state).unwrap_or_default();
    let mut p: Vec<_> =
        v["profile"]["info_cache"].as_object().into_iter().flatten().map(|(dir, i)| (dir.clone(), i["name"].as_str().unwrap_or(dir).to_string())).collect();
    p.sort();
    Ok(p)
}

/// Reading another app's data on the Mac: missing is None; EPERM (macOS guards it until the user chooses
/// the folder in the app) says how to allow it.
pub fn mac_read<T>(r: std::io::Result<T>) -> Result<Option<T>, String> {
    match r {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => Err(BLOCKED.into()),
        Err(e) => Err(e.to_string()),
    }
}

pub const BLOCKED: &str = "macOS is not letting Gnomac read Mac Chrome's data: click Import… in the app, which asks for Chrome's folder. \
    (Started from a terminal, it is the terminal that needs Full Disk Access, in System Settings → Privacy & Security.)";

fn sqlite(db: &Path, sql: &str) -> Result<String, String> {
    let out = crate::vm::output_within(Command::new("/usr/bin/sqlite3").arg(db).arg(sql), Duration::from_secs(60))?;
    crate::vm::ok(out, &db.display().to_string())
}

/// Passwords saved to a Google Account are in a database of their own, which Linux Chrome empties unless it is signed in
/// to that account: they go in with the profile's own. For a login that is in both, the profile's stays.
fn add_account_logins(src: &Path, tmp: &Path) -> Result<(), String> {
    const ACCOUNT: &str = "Login Data For Account";
    let main = tmp.join("Login Data");
    if snapshot(&src.join(ACCOUNT), tmp)?.is_none() {
        return Ok(());
    }
    let cols = sqlite(&main, r#"SELECT group_concat('"' || name || '"') FROM pragma_table_info('logins') WHERE name <> 'id'"#)?;
    let cols = cols.trim();
    let from = tmp.join(ACCOUNT).display().to_string().replace('\'', "''");
    sqlite(&main, &format!("ATTACH '{from}' AS account; INSERT OR IGNORE INTO main.logins ({cols}) SELECT {cols} FROM account.logins;")).map(drop)
}

/// Drop Google's cookies from the copy, and what is left of them in the file.
fn drop_google(db: &Path) -> Result<(), String> {
    sqlite(db, &format!("PRAGMA secure_delete = ON; DELETE FROM cookies WHERE {GOOGLE}; VACUUM;")).map(drop)
}

/// Chrome keeps the bookmarks of a signed-in Google Account in a file of their own: one tree of both, or None without any.
/// Chrome numbers the entries anew when it finds the checksum missing.
fn bookmarks(own: Option<Vec<u8>>, account: Option<Vec<u8>>) -> Option<Vec<u8>> {
    let read = |b: Option<Vec<u8>>| serde_json::from_slice::<serde_json::Value>(&b?).ok().filter(|v| v["roots"].is_object());
    let (mut all, more) = match (read(own), read(account)) {
        (Some(a), b) => (a, b),
        (None, b) => (b?, None),
    };
    let top = all.as_object_mut()?;
    top.remove("checksum");
    top.remove("sync_metadata"); // the account's state on this Mac
    for (name, root) in more.iter().flat_map(|m| m["roots"].as_object()).flatten() {
        if let (Some(to), Some(from)) = (top["roots"][name]["children"].as_array_mut(), root["children"].as_array()) {
            to.extend(from.iter().cloned());
        }
    }
    serde_json::to_vec(&all).ok()
}

/// "37 passwords", and what is missing: why there are none, or how many could not be read.
fn counted(n: usize, of: usize, what: &str) -> String {
    match of - n {
        0 if n == 0 && what == "passwords" => "no passwords (this profile has none saved on this Mac; signing in to Chrome in Linux brings synced ones)".into(),
        0 => format!("{n} {what}"),
        lost => format!("{n} {what} ({lost} more could not be decrypted)"),
    }
}

/// A consistent copy of a Chrome database that Chrome may have open: the file plus its journal, then folded together.
fn snapshot(src: &Path, tmp: &Path) -> Result<Option<Vec<u8>>, String> {
    if !src.exists() {
        return Ok(None);
    }
    let dst = tmp.join(src.file_name().unwrap());
    for ext in ["", "-wal", "-journal"] {
        let s = PathBuf::from(format!("{}{ext}", src.display()));
        if s.exists() {
            std::fs::copy(&s, format!("{}{ext}", dst.display())).map_err(|e| format!("{}: {e}", s.display()))?;
        }
    }
    sqlite(&dst, "PRAGMA journal_mode=DELETE;")?;
    std::fs::read(&dst).map(Some).map_err(|e| e.to_string())
}

fn major(version: &str) -> u32 {
    version.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok()).unwrap_or(0)
}

/// A script that may use the functions of guest/chrome.sh.
pub fn guest(script: &str) -> String {
    format!("{}\n{script}", crate::provision::asset("chrome.sh"))
}

/// The Chrome that Omarchy keeps running without a window, stopped until this is dropped: also when an import fails.
struct Paused<'a>(&'a Vm, &'a str, bool);

impl<'a> Paused<'a> {
    fn new(o: &'a Vm, machine: &'a str) -> Self {
        Paused(o, machine, o.peek(machine, &guest("chrome_pause"), crate::vm::SLOW).is_ok_and(|s| s.contains("PAUSED")))
    }
}

impl Drop for Paused<'_> {
    fn drop(&mut self) {
        if self.2 {
            let _ = self.0.peek(self.1, &guest("chrome_back"), crate::vm::SLOW);
        }
    }
}

/// Linux Chrome must be closed and no older than Mac Chrome (an older one can't open newer databases).
pub fn preflight(o: &Vm, machine: &str) -> Result<(), String> {
    let out = o.script_within(
        machine,
        "pgrep -xu $(id -u) chrome >/dev/null && echo RUNNING; google-chrome-stable --version 2>/dev/null || echo MISSING",
        Some(crate::vm::SLOW),
        &mut |_| {},
    )?;
    if out.contains("MISSING") {
        return Err("Google Chrome isn't installed in Linux: turn it on in Apps first".into());
    }
    if out.contains("RUNNING") {
        return Err("Chrome is open in Linux: quit it there, then import again".into());
    }
    let mac = Command::new("/usr/bin/defaults")
        .args(["read", "/Applications/Google Chrome.app/Contents/Info", "CFBundleShortVersionString"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    if major(&mac) > major(&out) {
        return Err(format!("Linux Chrome ({}) is older than Mac Chrome ({}): run Update System first", out.trim(), mac.trim()));
    }
    Ok(())
}

/// Returns e.g. "412 cookies, 37 passwords, bookmarks, history".
pub fn import(o: &Vm, machine: &str, profile: &str) -> Result<String, String> {
    let _paused = Paused::new(o, machine);
    preflight(o, machine)?;
    let src = chrome_dir().join(profile);
    if !src.is_dir() {
        return Err(format!("no Chrome profile '{profile}' on this Mac"));
    }
    let pw = match std::env::var("GNOMAC_CHROME_SAFE_STORAGE") {
        Ok(p) => p.into_bytes(), // tests: a throwaway Chrome run with --use-mock-keychain
        Err(_) => keychain_password()?,
    };
    let (mac, linux) = (derive(&pw, 1003)?, derive(b"peanuts", 1)?);
    drop(pw);
    let tmp = std::env::temp_dir().join(format!("gnomac-chrome-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let r = (|| {
        let (mut files, mut updates, mut counts) = (vec![], serde_json::Map::new(), vec![]);
        for &(file, table, col) in SECRET {
            if snapshot(&src.join(file), &tmp)?.is_none() {
                continue;
            }
            if file == "Login Data" {
                add_account_logins(&src, &tmp)?;
            } else {
                drop_google(&tmp.join(file))?;
            }
            let data = std::fs::read(tmp.join(file)).map_err(|e| e.to_string())?;
            let rows = sqlite(&tmp.join(file), &format!("SELECT rowid || '|' || hex({col}) FROM {table} WHERE length({col}) > 3"))?;
            let fixed: Vec<_> = rows
                .lines()
                .filter_map(|l| {
                    let (id, hex) = l.split_once('|')?;
                    let blob: Vec<u8> = (0..hex.len()).step_by(2).filter_map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect();
                    let new = transcode(&mac, &linux, &blob)?;
                    Some(serde_json::json!([id.parse::<i64>().ok()?, new.iter().map(|b| format!("{b:02x}")).collect::<String>()]))
                })
                .collect();
            counts.push(counted(fixed.len(), rows.lines().count(), if file == "Cookies" { "cookies" } else { "passwords" }));
            updates.insert(file.into(), fixed.into());
            files.push((file, data));
        }
        // Preferences are left out: they hold Mac paths and per-machine hashes
        match bookmarks(std::fs::read(src.join("Bookmarks")).ok(), std::fs::read(src.join("AccountBookmarks")).ok()) {
            Some(d) => {
                files.push(("Bookmarks", d));
                counts.push("bookmarks".into());
            }
            None => counts.push("no bookmarks (none are saved on this Mac; signing in to Chrome in Linux brings synced ones)".into()),
        }
        if let Some(d) = snapshot(&src.join("History"), &tmp)? {
            files.push(("History", d));
            counts.push("history".into());
        }
        let header =
            serde_json::json!({ "files": files.iter().map(|(f, d)| serde_json::json!([f, d.len()])).collect::<Vec<_>>(), "updates": updates, "keep": GOOGLE });
        send(o, machine, &header.to_string(), &files)?;
        Ok(counts.join(", "))
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    r
}

/// Header line, then each file's bytes, into the guest script's stdin.
fn send(o: &Vm, machine: &str, header: &str, files: &[(&str, Vec<u8>)]) -> Result<(), String> {
    let input: Vec<u8> = [header.as_bytes(), b"\n"].concat().into_iter().chain(files.iter().flat_map(|(_, d)| d.iter().copied())).collect();
    o.python(machine, GUEST, &[], &input, Duration::from_secs(300)).map(drop).map_err(|e| format!("import into Linux Chrome failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcodes_mac_secret_for_linux() {
        let (mac, linux) = (derive(b"mock_password", 1003).unwrap(), derive(b"peanuts", 1).unwrap());
        let blob = [b"v10".as_slice(), &aes(false, &mac, b"session=abc").unwrap()].concat();
        let out = transcode(&mac, &linux, &blob).unwrap();
        assert_eq!(aes(true, &linux, &out[3..]).unwrap(), b"session=abc");
        assert!(transcode(&mac, &linux, b"plain").is_none());
        assert_eq!(counted(3, 5, "passwords"), "3 passwords (2 more could not be decrypted)");
        assert!(counted(0, 0, "passwords").starts_with("no passwords") && counted(0, 0, "cookies") == "0 cookies");
        assert_eq!(major("Google Chrome 159.0.8154.112 "), 159);
    }

    #[test]
    fn passwords_of_the_google_account_come_along() {
        let d = std::env::temp_dir().join(format!("gnomac-logins-{}", std::process::id()));
        let (src, tmp) = (d.join("it's a profile"), d.join("tm'p"));
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&tmp).unwrap();
        let table = "CREATE TABLE logins (site, user, password_value, id INTEGER PRIMARY KEY AUTOINCREMENT, UNIQUE (site, user));";
        sqlite(&src.join("Login Data"), &format!("{table} INSERT INTO logins VALUES ('a', 'me', 'own', 1);")).unwrap();
        sqlite(&src.join("Login Data For Account"), &format!("{table} INSERT INTO logins VALUES ('a', 'me', 'x', 1), ('b', 'me', 'acc', 2);")).unwrap();
        snapshot(&src.join("Login Data"), &tmp).unwrap();
        add_account_logins(&src, &tmp).unwrap();
        assert_eq!(sqlite(&tmp.join("Login Data"), "SELECT site, password_value FROM logins ORDER BY site").unwrap(), "a|own\nb|acc\n");
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn google_sign_ins_stay_on_the_mac() {
        let db = std::env::temp_dir().join(format!("gnomac-cookies-{}", std::process::id()));
        let _ = std::fs::remove_file(&db);
        let google = [
            ".google.com",
            "accounts.google.com",
            ".google.fi",
            ".google.co.uk",
            "mail.google.com.au",
            ".youtube.com",
            "www.youtube.com",
            "gemini.google",
            ".googleusercontent.com",
        ];
        let others = ["github.com", ".notgoogle.com", "google.example.com", "youtube.com.example.org", ".myyoutube.com"];
        let rows: Vec<_> =
            google.iter().map(|h| (h, "gone")).chain(others.iter().map(|h| (h, "stays"))).map(|(h, v)| format!("('{h}', 'SID', '{v}')")).collect();
        let sql =
            format!("CREATE TABLE cookies (host_key, name, value); INSERT INTO cookies VALUES {}, ('.x.example', '__Secure-1PSIDTS', 'gone')", rows.join(","));
        sqlite(&db, &sql).unwrap();
        drop_google(&db).unwrap();
        assert_eq!(sqlite(&db, "SELECT host_key FROM cookies").unwrap().lines().collect::<Vec<_>>(), others);
        assert!(!String::from_utf8_lossy(&std::fs::read(&db).unwrap()).contains("gone"), "nothing of them is left in the file");
        std::fs::remove_file(&db).unwrap();
    }

    #[test]
    fn bookmarks_of_the_google_account_come_along() {
        let file =
            |n: &str| Some(format!(r#"{{"checksum":"x","sync_metadata":"s","roots":{{"bookmark_bar":{{"children":[{{"name":"{n}"}}]}}}}}}"#).into_bytes());
        let names = |b: Option<Vec<u8>>| {
            let v: serde_json::Value = serde_json::from_slice(&b.unwrap()).unwrap();
            assert!(v["checksum"].is_null() && v["sync_metadata"].is_null());
            v["roots"]["bookmark_bar"]["children"].as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(names(bookmarks(file("own"), file("account"))), ["own", "account"]);
        assert_eq!(names(bookmarks(None, file("account"))), ["account"]);
        assert_eq!(names(bookmarks(file("own"), None)), ["own"]);
        assert!(bookmarks(None, Some(b"not json".to_vec())).is_none());
    }

    /// Known answers from independent implementations: Linux Chrome's v10 key (PBKDF2-HMAC-SHA1 of "peanuts",
    /// "saltysalt", 1 round, 16 bytes; Python hashlib), and a v10 secret made with
    /// `printf gnomac-secret | openssl enc -aes-128-cbc -K <key> -iv 20202020202020202020202020202020`.
    #[test]
    fn linux_v10_known_answers() {
        let linux = derive(b"peanuts", 1).unwrap();
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        assert_eq!(hex(&linux), "fd621fe5a2b402539dfa147ca9272778");
        let ct = [0xfe, 0x8d, 0x2d, 0x66, 0xe2, 0x59, 0x92, 0x35, 0x41, 0xf9, 0x5b, 0x87, 0x73, 0x74, 0xf5, 0x7c];
        assert_eq!(aes(true, &linux, &ct).unwrap(), b"gnomac-secret");
        assert_eq!(aes(false, &linux, b"gnomac-secret").unwrap(), ct);
    }
}
