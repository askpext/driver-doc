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
