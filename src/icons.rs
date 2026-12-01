use rune::Icon;

macro_rules! glyph {
    ($name:ident, $file:literal) => {
        pub static $name: Icon = Icon::svg(
            $file,
            include_str!(concat!("../assets/icons/", $file, ".svg")),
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
        "driver doc" => &SYSTEM,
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
