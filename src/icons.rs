use rune::Icon;

pub static NOOK: Icon = Icon::svg("nook-mark", include_str!("../assets/brand/nook-mark.svg"));

// Optical variants keep punctuation strokes legible in compact controls.
mod small {
    use rune::Icon;
    pub static SOUND: Icon = Icon::svg(
        "ascii-small-headphones",
        include_str!("../assets/ascii/small/headphones.svg"),
    );
    pub static GRAPHICS: Icon = Icon::svg(
        "ascii-small-monitor",
        include_str!("../assets/ascii/small/monitor.svg"),
    );
    pub static NETWORK: Icon = Icon::svg(
        "ascii-small-wifi",
        include_str!("../assets/ascii/small/wifi.svg"),
    );
    pub static STORAGE: Icon = Icon::svg(
        "ascii-small-hard-drive",
        include_str!("../assets/ascii/small/hard-drive.svg"),
    );
    pub static ACCESSORIES: Icon = Icon::svg(
        "ascii-small-keyboard",
        include_str!("../assets/ascii/small/keyboard.svg"),
    );
    pub static SYSTEM: Icon = Icon::svg(
        "ascii-small-cpu",
        include_str!("../assets/ascii/small/cpu.svg"),
    );
    pub static BACK: Icon = Icon::svg(
        "ascii-small-arrow-left",
        include_str!("../assets/ascii/small/arrow-left.svg"),
    );
    pub static NEXT: Icon = Icon::svg(
        "ascii-small-chevron-right",
        include_str!("../assets/ascii/small/chevron-right.svg"),
    );
    pub static SEARCH: Icon = Icon::svg(
        "ascii-small-search",
        include_str!("../assets/ascii/small/search.svg"),
    );
    pub static REFRESH: Icon = Icon::svg(
        "ascii-small-rotate-cw",
        include_str!("../assets/ascii/small/rotate-cw.svg"),
    );
    pub static HISTORY: Icon = Icon::svg(
        "ascii-small-rotate-ccw-clock",
        include_str!("../assets/ascii/small/rotate-ccw-clock.svg"),
    );
    pub static ALL: Icon = Icon::svg(
        "ascii-small-grid-2x2",
        include_str!("../assets/ascii/small/grid-2x2.svg"),
    );
    pub static MEMORY: Icon = Icon::svg(
        "ascii-small-memory-stick",
        include_str!("../assets/ascii/small/memory-stick.svg"),
    );
    pub static ACTIVITY: Icon = Icon::svg(
        "ascii-small-activity",
        include_str!("../assets/ascii/small/activity.svg"),
    );
    pub static LAYERS: Icon = Icon::svg(
        "ascii-small-layers",
        include_str!("../assets/ascii/small/layers.svg"),
    );
    pub static GLOBE: Icon = Icon::svg(
        "ascii-small-globe",
        include_str!("../assets/ascii/small/globe.svg"),
    );
    pub static CODE: Icon = Icon::svg(
        "ascii-small-code-xml",
        include_str!("../assets/ascii/small/code-xml.svg"),
    );
    pub static NOTES: Icon = Icon::svg(
        "ascii-small-notebook",
        include_str!("../assets/ascii/small/notebook.svg"),
    );
    pub static PHONE: Icon = Icon::svg(
        "ascii-small-smartphone",
        include_str!("../assets/ascii/small/smartphone.svg"),
    );
    pub static CHAT: Icon = Icon::svg(
        "ascii-small-message-circle",
        include_str!("../assets/ascii/small/message-circle.svg"),
    );
    pub static APP: Icon = Icon::svg(
        "ascii-small-app-window",
        include_str!("../assets/ascii/small/app-window.svg"),
    );
    pub static FOLDER: Icon = Icon::svg(
        "ascii-small-folder-open",
        include_str!("../assets/ascii/small/folder-open.svg"),
    );
    pub static COPY: Icon = Icon::svg(
        "ascii-small-copy",
        include_str!("../assets/ascii/small/copy.svg"),
    );
    pub static CLIPBOARD: Icon = Icon::svg(
        "ascii-small-clipboard-list",
        include_str!("../assets/ascii/small/clipboard-list.svg"),
    );
    pub static PIN: Icon = Icon::svg(
        "ascii-small-pin",
        include_str!("../assets/ascii/small/pin.svg"),
    );
    pub static TRANSFERS: Icon = Icon::svg(
        "ascii-small-arrow-left-right",
        include_str!("../assets/ascii/small/arrow-left-right.svg"),
    );
    pub static PREVIEW: Icon = Icon::svg(
        "ascii-small-eye",
        include_str!("../assets/ascii/small/eye.svg"),
    );
    pub static DOWNLOAD: Icon = Icon::svg(
        "ascii-small-download",
        include_str!("../assets/ascii/small/download.svg"),
    );
    pub static CONTROL: Icon = Icon::svg(
        "ascii-small-sliders-horizontal",
        include_str!("../assets/ascii/small/sliders-horizontal.svg"),
    );
    pub static VOLUME: Icon = Icon::svg(
        "ascii-small-volume-2",
        include_str!("../assets/ascii/small/volume-2.svg"),
    );
    pub static MUTE: Icon = Icon::svg(
        "ascii-small-volume-x",
        include_str!("../assets/ascii/small/volume-x.svg"),
    );
    pub static SUN: Icon = Icon::svg(
        "ascii-small-sun",
        include_str!("../assets/ascii/small/sun.svg"),
    );
    pub static BLUETOOTH: Icon = Icon::svg(
        "ascii-small-bluetooth",
        include_str!("../assets/ascii/small/bluetooth.svg"),
    );
    pub static BATTERY: Icon = Icon::svg(
        "ascii-small-battery",
        include_str!("../assets/ascii/small/battery.svg"),
    );
    pub static PLAY: Icon = Icon::svg(
        "ascii-small-play",
        include_str!("../assets/ascii/small/play.svg"),
    );
    pub static PAUSE: Icon = Icon::svg(
        "ascii-small-pause",
        include_str!("../assets/ascii/small/pause.svg"),
    );
    pub static PREVIOUS: Icon = Icon::svg(
        "ascii-small-skip-back",
        include_str!("../assets/ascii/small/skip-back.svg"),
    );
    pub static FORWARD: Icon = Icon::svg(
        "ascii-small-skip-forward",
        include_str!("../assets/ascii/small/skip-forward.svg"),
    );
    pub static CHECK: Icon = Icon::svg(
        "ascii-small-check",
        include_str!("../assets/ascii/small/check.svg"),
    );
}

pub fn at_size(glyph: &'static Icon, size: f32) -> &'static Icon {
    if size >= 32.0 {
        return glyph;
    }
    match glyph.name {
        "ascii-headphones" => &small::SOUND,
        "ascii-monitor" => &small::GRAPHICS,
        "ascii-wifi" => &small::NETWORK,
        "ascii-hard-drive" => &small::STORAGE,
        "ascii-keyboard" => &small::ACCESSORIES,
        "ascii-cpu" => &small::SYSTEM,
        "ascii-arrow-left" => &small::BACK,
        "ascii-chevron-right" => &small::NEXT,
        "ascii-search" => &small::SEARCH,
        "ascii-rotate-cw" => &small::REFRESH,
        "ascii-rotate-ccw-clock" => &small::HISTORY,
        "ascii-grid-2x2" => &small::ALL,
        "ascii-memory-stick" => &small::MEMORY,
        "ascii-activity" => &small::ACTIVITY,
        "ascii-layers" => &small::LAYERS,
        "ascii-globe" => &small::GLOBE,
        "ascii-code-xml" => &small::CODE,
        "ascii-notebook" => &small::NOTES,
        "ascii-smartphone" => &small::PHONE,
        "ascii-message-circle" => &small::CHAT,
        "ascii-app-window" => &small::APP,
        "ascii-folder-open" => &small::FOLDER,
        "ascii-copy" => &small::COPY,
        "ascii-clipboard-list" => &small::CLIPBOARD,
        "ascii-pin" => &small::PIN,
        "ascii-arrow-left-right" => &small::TRANSFERS,
        "ascii-eye" => &small::PREVIEW,
        "ascii-download" => &small::DOWNLOAD,
        "ascii-sliders-horizontal" => &small::CONTROL,
        "ascii-volume-2" => &small::VOLUME,
        "ascii-volume-x" => &small::MUTE,
        "ascii-sun" => &small::SUN,
        "ascii-bluetooth" => &small::BLUETOOTH,
        "ascii-battery" => &small::BATTERY,
        "ascii-play" => &small::PLAY,
        "ascii-pause" => &small::PAUSE,
        "ascii-skip-back" => &small::PREVIOUS,
        "ascii-skip-forward" => &small::FORWARD,
        "ascii-check" => &small::CHECK,
        _ => glyph,
    }
}

macro_rules! glyph {
    ($name:ident, $file:literal) => {
        pub static $name: Icon = Icon::svg(
            concat!("ascii-", $file),
            include_str!(concat!("../assets/ascii/regular/", $file, ".svg")),
        );
    };
}
glyph!(SOUND, "headphones");
glyph!(GRAPHICS, "monitor");
glyph!(NETWORK, "wifi");
glyph!(STORAGE, "hard-drive");
glyph!(ACCESSORIES, "keyboard");
glyph!(SYSTEM, "cpu");
glyph!(BACK, "arrow-left");
glyph!(NEXT, "chevron-right");
glyph!(SEARCH, "search");
glyph!(REFRESH, "rotate-cw");
glyph!(HISTORY, "rotate-ccw-clock");
glyph!(ALL, "grid-2x2");
glyph!(MEMORY, "memory-stick");
glyph!(ACTIVITY, "activity");
glyph!(LAYERS, "layers");
glyph!(GLOBE, "globe");
glyph!(CODE, "code-xml");
glyph!(NOTES, "notebook");
glyph!(PHONE, "smartphone");
glyph!(CHAT, "message-circle");
glyph!(APP, "app-window");
glyph!(FOLDER, "folder-open");
glyph!(COPY, "copy");
glyph!(CLIPBOARD, "clipboard-list");
glyph!(PIN, "pin");
glyph!(TRANSFERS, "arrow-left-right");
glyph!(PREVIEW, "eye");
glyph!(DOWNLOAD, "download");
glyph!(CONTROL, "sliders-horizontal");
glyph!(VOLUME, "volume-2");
glyph!(MUTE, "volume-x");
glyph!(SUN, "sun");
glyph!(BLUETOOTH, "bluetooth");
glyph!(BATTERY, "battery");
glyph!(PLAY, "play");
glyph!(PAUSE, "pause");
glyph!(PREVIOUS, "skip-back");
glyph!(FORWARD, "skip-forward");
glyph!(CHECK, "check");

pub fn application(name: &str) -> &'static Icon {
    match name.to_ascii_lowercase().as_str() {
        "google chrome" | "chrome" | "microsoft edge" | "msedge" | "firefox" | "comet"
        | "brave" | "opera" => &GLOBE,
        "visual studio code" | "code" | "codex" | "devenv" | "rider" => &CODE,
        "chatgpt" | "discord" | "slack" | "teams" | "ms-teams" => &CHAT,
        "explorer" => &FOLDER,
        "driver doc" | "nook" => &NOOK,
        _ => &APP,
    }
}

pub fn category(name: &str) -> &'static Icon {
    match name {
        "Audio" => &SOUND,
        "Graphics" => &GRAPHICS,
        "Network" => &NETWORK,
        "Storage" => &STORAGE,
        "Peripherals" => &ACCESSORIES,
        "System" => &SYSTEM,
        _ => &ALL,
    }
}
