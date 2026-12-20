//! Camera and microphone bridges. OrbStack has no camera passthrough, and its own microphone records silence
//! (it never asks macOS for mic access). So a small Mac helper, CamBridge.app (helper/CamBridge.swift, embedded in
//! this app's bundle), captures with AVFoundation and streams over TCP to <machine>.orb.local, where a user unit
//! turns the stream into a PipeWire camera ("Mac Camera") or source ("Mac Microphone").
//! The helper runs as its own LaunchAgent so macOS asks for camera/mic permission for CamBridge itself.
//! It is loaded from Application Support, not ~/Library/LaunchAgents: a bridge runs from "on" until "off" (or logout).
use crate::orb::Orb;
use std::path::PathBuf;
use std::process::Command;


#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Camera,
    Mic,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Camera => "dev.gnomac.camera-bridge",
            Kind::Mic => "dev.gnomac.mic-bridge",
        }
    }
    /// The standalone wl-iosurface scripts' LaunchAgent: same ports and guest units, so only one may run.
    fn legacy_label(self) -> &'static str {
        match self {
            Kind::Camera => "local.wl-iosurface.cambridge",
            Kind::Mic => "local.wl-iosurface.micbridge",
        }
    }
    fn unit(self) -> &'static str {
        match self {
            Kind::Camera => "mac-camera",
            Kind::Mic => "mac-mic",
        }
    }
    /// CamBridge args: host port [camera name] | host port mic [mic name]; "" picks the default device.
    pub fn helper_args(self, machine: &str) -> Vec<String> {
        let host = format!("{machine}.orb.local");
        match self {
            Kind::Camera => vec![host, "5600".into(), String::new()],
            Kind::Mic => vec![host, "5601".into(), "mic".into()],
        }
    }
}

pub fn support_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Library/Application Support/gnomac")
}

/// The helper inside our bundle (Contents/Helpers), or GNOMAC_CAMBRIDGE for development.
pub fn helper() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("GNOMAC_CAMBRIDGE") {
        return Some(PathBuf::from(p));
    }
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.parent()?.join("Helpers/CamBridge.app/Contents/MacOS/CamBridge");
    p.exists().then_some(p)
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn plist(label: &str, program: &str, args: &[String], log: &str) -> String {
    let args: String = std::iter::once(program).chain(args.iter().map(String::as_str)).map(|a| format!("<string>{}</string>", xml(a))).collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{}</string>
<key>ProgramArguments</key><array>{args}</array>
<key>StandardErrorPath</key><string>{}</string>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><false/>
</dict></plist>
"#,
        xml(label),
        xml(log)
    )
}

fn domain() -> String {
    let uid = Command::new("/usr/bin/id").arg("-u").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    format!("gui/{uid}")
}

fn loaded(label: &str) -> bool {
    Command::new("/bin/launchctl").args(["print", &format!("{}/{label}", domain())]).output().is_ok_and(|o| o.status.success())
}

pub fn running(kind: Kind) -> bool {
    loaded(kind.label())
}

fn unload(kind: Kind) {
    let target = format!("{}/{}", domain(), kind.label());
    let _ = Command::new("/bin/launchctl").args(["bootout", &target]).output();
    for _ in 0..50 {
        if !running(kind) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    } // bootout is asynchronous
}

pub fn start(orb: &Orb, machine: &str, kind: Kind) -> Result<(), String> {
    let helper = helper().ok_or("CamBridge helper not found (run the app from its .app bundle)")?;
    if loaded(kind.legacy_label()) {
        return Err(format!("another bridge ({}) is running on the same port: turn it off first", kind.legacy_label()));
    }
    orb.script(machine, &format!("systemctl --user enable --now {}", kind.unit()), &mut |_| {})?;
    let dir = support_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(format!("{}.plist", kind.label()));
    let log = dir.join(format!("{}.log", kind.label()));
    std::fs::write(&p, plist(kind.label(), &helper.to_string_lossy(), &kind.helper_args(machine), &log.to_string_lossy())).map_err(|e| e.to_string())?;
    unload(kind);
    let out = Command::new("/bin/launchctl").args(["bootstrap", &domain()]).arg(&p).output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("launchctl bootstrap: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

/// Stops the Mac side only (machine stopping): the guest unit stays enabled, so `start` resumes it later.
pub fn pause(kind: Kind) {
    unload(kind);
}

pub fn stop(orb: &Orb, machine: &str, kind: Kind) -> Result<(), String> {
    unload(kind);
    orb.script(machine, &format!("systemctl --user disable --now {}", kind.unit()), &mut |_| {}).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_shape() {
        let p = plist("dev.x", "/A b/CamBridge", &Kind::Mic.helper_args("gnome"), "/tmp/l&g");
        assert!(p.contains("<string>/A b/CamBridge</string><string>gnome.orb.local</string><string>5601</string><string>mic</string></array>"));
        assert!(p.contains("/tmp/l&amp;g") && p.contains("<key>KeepAlive</key><false/>"));
        assert_eq!(Kind::Camera.helper_args("m"), vec!["m.orb.local", "5600", ""]);
    }
}
