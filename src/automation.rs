//! Opt-in, same-account automation. CLI and MCP share this command boundary.
use crate::{Page, Section, State};
use rune::{ElementInfo, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

mod bridge;
mod cli;
mod mcp;
#[cfg(windows)]
#[allow(unsafe_code)]
mod secrets;
#[cfg(test)]
mod tests;
pub use cli::run as run_cli;

pub const MAX_MESSAGE: usize = 64 * 1024;
pub type Reply = Result<Value, String>;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Status,
    Inspect,
    Navigate {
        section: String,
    },
    Activate {
        id: String,
    },
    Processes {
        #[serde(default = "default_sort")]
        sort: String,
        #[serde(default = "default_limit")]
        limit: usize,
    },
    NotesSearch {
        query: String,
        #[serde(default = "default_limit")]
        limit: usize,
    },
}
fn default_sort() -> String {
    "memory".into()
}
fn default_limit() -> usize {
    20
}

pub struct Request {
    command: Command,
    reply: mpsc::SyncSender<Reply>,
    cancelled: Arc<AtomicBool>,
    deadline: Instant,
}
impl Request {
    fn live(&self) -> bool {
        !self.cancelled.load(Ordering::Acquire) && Instant::now() < self.deadline
    }
    fn send(self, reply: Reply) {
        if self.live() {
            let _ = self.reply.send(reply);
        }
    }
}

#[derive(Default)]
pub struct Automation {
    pub panel: bool,
    pub allow_notes: bool,
    pub notice: Option<String>,
    server: Option<bridge::Server>,
    incoming: Option<mpsc::Receiver<Request>>,
}
impl Automation {
    pub fn enabled(&self) -> bool {
        self.server.is_some()
    }
    pub fn stop(&mut self) {
        self.server = None;
        self.incoming = None;
        self.allow_notes = false;
        self.notice = None;
    }
}
pub fn toggle(s: &mut State) {
    if s.automation.enabled() {
        s.automation.stop();
        return;
    }
    let Some(waker) = s.waker.clone() else {
        return;
    };
    match bridge::Server::start(waker) {
        Ok((server, incoming)) => {
            s.automation.server = Some(server);
            s.automation.incoming = Some(incoming);
            s.automation.notice = None;
        }
        Err(error) => s.automation.notice = Some(error),
    }
}
pub fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let mut changed = false;
    // Work arrives through a sleeping listener and wakes Rune; no timer or polling thread.
    for _ in 0..8 {
        let request = s
            .automation
            .incoming
            .as_ref()
            .and_then(|rx| rx.try_recv().ok());
        let Some(request) = request else {
            break;
        };
        if !request.live() {
            continue;
        }
        if !s.automation.enabled() {
            request.send(Err("Agent access is disabled.".into()));
            continue;
        }
        if matches!(request.command, Command::Inspect) {
            tx.read_elements(move |s: &mut State, elements, _| {
                let result = if s.automation.enabled() {
                    Ok(inspect(s, elements))
                } else {
                    Err("Agent access is disabled.".into())
                };
                request.send(result);
            });
            changed = true;
        } else {
            let result = execute(s, &request.command);
            changed |= !matches!(request.command, Command::Status | Command::Processes { .. });
            request.send(result);
        }
    }
    changed
}

pub fn section_name(section: Section) -> &'static str {
    match section {
        Section::Drivers => "drivers",
        Section::Processes => "processes",
        Section::Storage => "storage",
        Section::Files => "files",
        Section::Apps => "apps",
        Section::Control => "control",
        Section::Clipboard => "clipboard",
        Section::Transfers => "transfers",
        Section::Downloads => "downloads",
        Section::Discover => "discover",
        Section::Notes => "notes",
        Section::Pocket => "pocket",
        Section::Workspaces => "workspaces",
        Section::Excalidraw => "excalidraw",
    }
}
fn section(value: &str) -> Option<Section> {
    Some(match value {
        "drivers" => Section::Drivers,
        "processes" => Section::Processes,
        "storage" => Section::Storage,
        "files" => Section::Files,
        "apps" => Section::Apps,
        "control" => Section::Control,
        "clipboard" => Section::Clipboard,
        "transfers" => Section::Transfers,
        "downloads" => Section::Downloads,
        "discover" => Section::Discover,
        "notes" => Section::Notes,
        "pocket" => Section::Pocket,
        "workspaces" => Section::Workspaces,
        "excalidraw" => Section::Excalidraw,
        _ => return None,
    })
}
fn nav_id(id: &str) -> Option<Section> {
    id.strip_prefix("nav-").and_then(section)
}
fn category(id: &str) -> Option<&'static str> {
    match id {
        "category-Audio" => Some("Audio"),
        "category-Graphics" => Some("Graphics"),
        "category-Network" => Some("Network"),
        "category-Storage" => Some("Storage"),
        "category-Peripherals" => Some("Peripherals"),
        "category-System" => Some("System"),
        _ => None,
    }
}
fn activatable(s: &State, id: &str) -> bool {
    nav_id(id).is_some()
        || (!s.automation.panel
            && s.section == Section::Drivers
            && match s.page {
                Page::Overview => {
                    category(id).is_some() || id == "all-drivers" || id == "nav-changes"
                }
                _ => id == "back" || id == "nav-changes",
            })
}
pub fn execute(s: &mut State, command: &Command) -> Reply {
    match command {
        Command::Status => Ok(
            json!({"app":"Nook","version":env!("CARGO_PKG_VERSION"),"enabled":s.automation.enabled(),"section":section_name(s.section),"notes_allowed":s.automation.allow_notes,"scope":["visible_ui_metadata","navigation","process_summaries"],"unsupported":["file_writes","clipboard_contents","end_task","uninstall","system_settings"]}),
        ),
        Command::Navigate { section: name } => {
            let target =
                section(name).ok_or("Unknown section. Use a permanent sidebar section name.")?;
            if target == Section::Transfers && !s.files.operations.show_transfers() {
                return Err("Transfers is not currently available.".into());
            }
            s.automation.panel = false;
            s.switch_section(target);
            Ok(json!({"section":section_name(s.section),"requested":true}))
        }
        Command::Activate { id } => {
            if !activatable(s, id) {
                return Err(
                    "This control is not available for agent activation. Nothing was executed."
                        .into(),
                );
            }
            if let Some(target) = nav_id(id) {
                return execute(
                    s,
                    &Command::Navigate {
                        section: section_name(target).into(),
                    },
                );
            }
            if let Some(name) = category(id) {
                s.open_category(name);
            } else {
                match id.as_str() {
                    "back" => s.back(),
                    "nav-changes" => s.page = Page::Changes,
                    "all-drivers" => s.open_category("All devices"),
                    _ => return Err("Unsupported activation.".into()),
                }
            }
            Ok(json!({"activated":id,"section":section_name(s.section)}))
        }
        Command::Processes { sort, limit } => {
            if !(1..=100).contains(limit) {
                return Err("limit must be between 1 and 100.".into());
            }
            if !["memory", "cpu", "name"].contains(&sort.as_str()) {
                return Err("sort must be memory, cpu, or name.".into());
            }
            let Some(snapshot) = &s.processes.snapshot else {
                return Ok(
                    json!({"ready":false,"processes":[],"hint":"Navigate to processes and wait for its next sample."}),
                );
            };
            let mut list: Vec<_> = snapshot.processes.iter().collect();
            list.sort_by(|a, b| {
                match sort.as_str() {
                    "cpu" => b.cpu.unwrap_or(-1.0).total_cmp(&a.cpu.unwrap_or(-1.0)),
                    "name" => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                    _ => b.memory.cmp(&a.memory),
                }
                .then_with(|| a.identity.pid.cmp(&b.identity.pid))
            });
            Ok(
                json!({"ready":true,"sample_source":"Nook process monitor; may be stale when its section is hidden","total":list.len(),"processes":list.into_iter().take(*limit).map(|p|json!({"pid":p.identity.pid,"created":p.identity.created,"name":p.name,"cpu_percent":p.cpu,"memory_bytes":p.memory,"protected":p.end_blocked.is_some()})).collect::<Vec<_>>()}),
            )
        }
        Command::NotesSearch { query, limit } => {
            if !s.automation.allow_notes {
                return Err(
                    "Notes access is off. Enable it in Nook's Agent access panel first.".into(),
                );
            }
            if query.len() > 256 || !(1..=20).contains(limit) {
                return Err(
                    "Use a query of at most 256 bytes and a limit between 1 and 20.".into(),
                );
            }
            if !s.notes.loaded {
                if let Some(waker) = s.waker.clone() {
                    s.notes.initialize(waker);
                }
                return Ok(
                    json!({"ready":false,"notes":[],"hint":"Notes is loading; retry after it is ready."}),
                );
            }
            let q = query.to_lowercase();
            let matches: Vec<_> = s
                .notes
                .notes
                .iter()
                .filter(|n| !n.trashed && n.text.to_lowercase().contains(&q))
                .collect();
            Ok(
                json!({"ready":true,"total":matches.len(),"notes":matches.into_iter().take(*limit).map(|n|json!({"id":n.id,"title":n.title(),"snippet":n.snippet(),"revision":n.revision})).collect::<Vec<_>>()}),
            )
        }
        Command::Inspect => Err("UI inspection needs the presented frame.".into()),
    }
}

fn clipped(value: Option<&str>) -> Option<String> {
    value.map(|s| s.chars().take(256).collect())
}
pub fn inspect(s: &State, elements: &[ElementInfo]) -> Value {
    let private = matches!(
        s.section,
        Section::Clipboard | Section::Pocket | Section::Excalidraw
    ) || (matches!(s.section, Section::Notes | Section::Workspaces)
        && !s.automation.allow_notes);
    let expected = if s.automation.panel {
        "agent-access-panel"
    } else {
        match s.section {
            Section::Drivers => match s.page {
                Page::Overview => "home",
                Page::Category => "category-sheet",
                Page::Device => "details",
                Page::Changes => "changes-page",
            },
            Section::Processes => "processes-page",
            Section::Storage => "storage-page",
            Section::Files => "files-page",
            Section::Apps => "apps-page",
            Section::Control => "control-page",
            Section::Clipboard => "clipboard-page",
            Section::Transfers => "transfers-page",
            Section::Downloads => "downloads-page",
            Section::Discover => "discover-page",
            Section::Notes => "notes-page",
            Section::Pocket => "pocket-page",
            Section::Workspaces => "workspaces-page",
            Section::Excalidraw => "excalidraw-page",
        }
    };
    let active: Vec<_> = elements
        .iter()
        .filter(|e| !e.exiting && !e.virtual_extent)
        .collect();
    let ready = active.iter().any(|e| e.key.as_deref() == Some(expected));
    let rows: Vec<_>=active.iter().filter(|e|e.key.is_some()).take(400).map(|e| {
        let key=e.key.as_deref().unwrap_or_default();
        let redact=private && nav_id(key).is_none() && key!="brand" && !key.starts_with("agent-");
        json!({"id":key.chars().take(256).collect::<String>(),"role":e.role,"label":if redact {None} else {clipped(e.label.as_deref())},"text":if redact {None} else {clipped(e.text.as_deref())},"redacted":redact,"rect":e.rect,"visible_rect":e.visible,"focused":e.focused,"inert":e.inert,"focusable":e.focusable,"moving":e.moving,"text_cut":e.text_cut,"agent_activatable":!e.inert && e.visible[2]>0.0 && e.visible[3]>0.0 && activatable(s,key)})
    }).scan(0usize,|used,row| { *used+=serde_json::to_vec(&row).map_or(MAX_MESSAGE,|b|b.len()); (*used<48*1024).then_some(row) }).collect();
    json!({"section":section_name(s.section),"ready":ready,"frame":"last presented frame; retry while ready is false or moving is true","private_content_redacted":private,"truncated":active.iter().filter(|e|e.key.is_some()).count()>rows.len(),"elements":rows})
}
