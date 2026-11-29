use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Driver {
    pub id: String,
    pub name: String,
    pub class: String,
    pub provider: String,
    pub version: String,
    pub date: String,
    pub inf: String,
    pub signed: bool,
    pub problem: Option<u32>,
}

impl Driver {
    pub fn category(&self) -> &'static str {
        match self.class.to_ascii_uppercase().as_str() {
            "DISPLAY" => "Graphics",
            "NET" => "Network",
            "MEDIA" | "AUDIOENDPOINT" => "Audio",
            "DISKDRIVE" | "SCSIADAPTER" | "HDC" | "STORAGE" | "VOLUME" => "Storage",
            "HIDCLASS" | "KEYBOARD" | "MOUSE" | "USB" | "BLUETOOTH" | "IMAGE" | "CAMERA"
            | "PRINTER" => "Peripherals",
            _ => "System",
        }
    }
    pub fn has_problem(&self) -> bool {
        self.problem.is_some_and(|code| code != 0)
    }
    pub fn matches(&self, query: &str) -> bool {
        [
            &self.name,
            &self.provider,
            &self.version,
            &self.id,
            &self.inf,
            &self.class,
        ]
        .iter()
        .any(|value| value.to_lowercase().contains(query))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Inventory {
    pub computer: String,
    pub captured_at: String,
    pub drivers: Vec<Driver>,
}

impl Inventory {
    pub fn normalize(&mut self) {
        self.drivers.sort_by_key(|driver| {
            (
                category_order(driver.category()),
                driver.name.to_lowercase(),
                driver.id.clone(),
            )
        });
        self.drivers.dedup_by(|a, b| a.id == b.id);
    }
    pub fn changed<'a>(&'a self, baseline: &'a Self) -> Vec<(&'a Driver, &'a Driver)> {
        let old: HashMap<_, _> = baseline
            .drivers
            .iter()
            .map(|driver| (driver.id.as_str(), driver))
            .collect();
        self.drivers
            .iter()
            .filter_map(|driver| {
                let previous = old.get(driver.id.as_str())?;
                (driver.version != previous.version || driver.inf != previous.inf)
                    .then_some((driver, *previous))
            })
            .collect()
    }
}

fn category_order(category: &str) -> usize {
    [
        "Graphics",
        "Network",
        "Audio",
        "Storage",
        "Peripherals",
        "System",
    ]
    .iter()
    .position(|c| *c == category)
    .unwrap_or(6)
}

pub fn scan() -> Result<Inventory, String> {
    use std::{
        io::Read,
        process::{Command, Stdio},
        time::{Duration, Instant},
    };
    let mut command = Command::new("powershell.exe");
    command.args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        include_str!("../scripts/inventory.ps1"),
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not start Windows inventory: {e}"))?;
    // Drain both pipes on workers so a large inventory cannot fill the pipe and stall the child.
    let stdout = child.stdout.take().ok_or("Missing inventory output pipe")?;
    let stderr = child.stderr.take().ok_or("Missing inventory error pipe")?;
    let reader = |mut stream: Box<dyn Read + Send>| {
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            stream.read_to_end(&mut bytes).map(|_| bytes)
        })
    };
    let output = reader(Box::new(stdout));
    let errors = reader(Box::new(stderr));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < Duration::from_secs(45) => {
                std::thread::sleep(Duration::from_millis(80))
            }
            result => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match result {
                    Err(e) => format!("Windows inventory failed: {e}"),
                    _ => "Windows inventory timed out after 45 seconds. Try scanning again.".into(),
                });
            }
        }
    };
    let bytes = output
        .join()
        .map_err(|_| "Inventory reader failed")?
        .map_err(|e| e.to_string())?;
    let error_bytes = errors
        .join()
        .map_err(|_| "Error reader failed")?
        .map_err(|e| e.to_string())?;
    if !status.success() {
        return Err(format!(
            "Windows inventory failed: {}",
            String::from_utf8_lossy(&error_bytes)
        ));
    }
    let mut inventory: Inventory = serde_json::from_slice(&bytes)
        .map_err(|e| format!("Could not read Windows inventory: {e}"))?;
    inventory.normalize();
    Ok(inventory)
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("DriverDoc")
}

pub fn load_baseline() -> Result<Option<Inventory>, String> {
    let path = data_dir().join("baseline.json");
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("Saved snapshot could not be read: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Saved snapshot could not be opened: {e}")),
    }
}

pub fn save_baseline(inventory: &Inventory) -> Result<(), String> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(inventory).map_err(|e| e.to_string())?;
    // Write the complete file before replacing the previous baseline.
    let temp = dir.join("baseline.tmp");
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(temp, dir.join("baseline.json")).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn driver(id: &str, version: &str) -> Driver {
        Driver {
            id: id.into(),
            name: "Graphics device".into(),
            class: "DISPLAY".into(),
            provider: "Vendor".into(),
            version: version.into(),
            date: String::new(),
            inf: "oem1.inf".into(),
            signed: true,
            problem: Some(0),
        }
    }
    #[test]
    fn changes_follow_device_identity_and_package_not_list_position() {
        let old = Inventory {
            computer: "PC".into(),
            captured_at: "before".into(),
            drivers: vec![driver("a", "1"), driver("b", "2")],
        };
        let mut current = old.clone();
        current.drivers.reverse();
        current.drivers[1].version = "3".into();
        current.drivers.push(driver("new", "1"));
        let changed = current.changed(&old);
        assert_eq!(changed.len(), 1);
        assert_eq!((&*changed[0].0.id, &*changed[0].1.version), ("a", "1"));
        current.drivers[0].inf = "oem2.inf".into();
        assert_eq!(current.changed(&old).len(), 2);
    }
    #[test]
    fn unknown_status_is_not_a_device_problem_and_search_covers_ids() {
        let mut d = driver("PCI\\VEN_1234", "1");
        d.problem = None;
        assert!(!d.has_problem());
        assert!(d.matches("ven_1234"));
        d.problem = Some(28);
        assert!(d.has_problem());
        assert_eq!(d.category(), "Graphics");
    }
}
