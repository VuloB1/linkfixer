#![cfg_attr(windows, windows_subsystem = "windows")]

//! LinkFixer: convierte en el portapapeles los posts de X, Instagram, Bluesky,
//! TikTok, Facebook, Reddit y YouTube a enlaces que Discord y Telegram
//! reproducen en el chat. Local y visible: la conversion no usa red, ni hooks
//! ni inyeccion. Solo lee y escribe el texto del portapapeles. Vive en la
//! bandeja; cerrar la ventana la oculta, y el unico arranque automatico es
//! "Iniciar con Windows" (HKCU\...\Run), que abre la app oculta.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::{
    AnyWindowHandle, App, AssetSource, Bounds, Context, FontWeight, InteractiveElement,
    IntoElement,
    ParentElement, QuitMode, Render, SharedString, Styled, Task, TaskExt, TitlebarOptions,
    Window, WindowBounds, WindowControlArea, WindowOptions, div, img, prelude::*, px, rgb, size,
    svg,
};
use gpui_platform::application;

/// Set only by the explicit Exit actions (button / tray menu), so those
/// really close the window while the window's X just minimizes to the tray.
static FORCE_QUIT: AtomicBool = AtomicBool::new(false);


struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "icon.png" => Some(Cow::Borrowed(include_bytes!("../assets/icon-256.png"))),
            "mark.png" => Some(Cow::Borrowed(include_bytes!("../assets/mark.png"))),
            _ => None,
        })
    }

    fn list(&self, _path: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec!["icon.png".into(), "mark.png".into()])
    }
}


/// Which network a converted link belongs to (for the saved counters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Network {
    X,
    Instagram,
    YouTube,
    Bluesky,
    TikTok,
    Facebook,
    Reddit,
}

impl Network {
    fn label(self) -> &'static str {
        match self {
            Network::X => "X",
            Network::Instagram => "Instagram",
            Network::YouTube => "YouTube",
            Network::Bluesky => "Bluesky",
            Network::TikTok => "TikTok",
            Network::Facebook => "Facebook",
            Network::Reddit => "Reddit",
        }
    }

    const ALL: [Network; 7] = [
        Network::X,
        Network::Instagram,
        Network::YouTube,
        Network::Bluesky,
        Network::TikTok,
        Network::Facebook,
        Network::Reddit,
    ];
}

/// Outcome of converting one clipboard text: the new text plus how many
/// links of each network were converted (usually a single link in total).
#[derive(Debug, PartialEq)]
struct Converted {
    text: String,
    x: u64,
    instagram: u64,
    youtube: u64,
    bluesky: u64,
    tiktok: u64,
    facebook: u64,
    reddit: u64,
    last_network: Option<Network>,
}

/// Hosts recognized (longest first so `www.`/`mobile.` win over the bare host)
/// mapped to the embed-friendly host. Only the host span is replaced; scheme,
/// path, query and fragment pass through untouched. A host only counts when
/// the path right after it is a post: `/status/` on X, `/reel/` or `/p/` on
/// Instagram, a Bluesky post, a TikTok video/photo, or a Facebook
/// reel/watch/video. Profiles and every other page stay exactly as copied.
const REPLACEMENTS: [(&str, &str, Network); 20] = [
    ("www.instagram.com", "kkinstagram.com", Network::Instagram),
    ("mobile.twitter.com", "vxtwitter.com", Network::X),
    ("www.twitter.com", "vxtwitter.com", Network::X),
    ("www.x.com", "vxtwitter.com", Network::X),
    ("www.tiktok.com", "www.tiktokfix.com", Network::TikTok),
    ("vm.tiktok.com", "vm.tiktokfix.com", Network::TikTok),
    ("vt.tiktok.com", "vt.tiktokfix.com", Network::TikTok),
    ("www.facebook.com", "embeds.now/facebook.com", Network::Facebook),
    ("instagram.com", "kkinstagram.com", Network::Instagram),
    ("m.tiktok.com", "m.tiktokfix.com", Network::TikTok),
    ("m.facebook.com", "embeds.now/facebook.com", Network::Facebook),
    ("twitter.com", "vxtwitter.com", Network::X),
    ("tiktok.com", "tiktokfix.com", Network::TikTok),
    ("facebook.com", "embeds.now/facebook.com", Network::Facebook),
    ("bsky.app", "fxbsky.app", Network::Bluesky),
    ("www.reddit.com", "vxreddit.com", Network::Reddit),
    ("old.reddit.com", "vxreddit.com", Network::Reddit),
    ("np.reddit.com", "vxreddit.com", Network::Reddit),
    ("reddit.com", "vxreddit.com", Network::Reddit),
    ("x.com", "vxtwitter.com", Network::X),
];

/// YouTube hosts whose video links become direct file links instead of a
/// host swap (see the YouTube branch in `convert_inner`).
const YT_HOSTS: [&str; 5] = [
    "music.youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "youtube.com",
    "youtu.be",
];

fn prev_ok(c: Option<char>) -> bool {
    c.is_none_or(|c| {
        c.is_whitespace()
            || matches!(c, '/' | ':' | '@' | '"' | '\'' | '(' | '<' | '[' | '{' | '=' | '>' | ',' | ';')
    })
}

fn next_ok(c: Option<char>) -> bool {
    c.is_none_or(|c| {
        c.is_whitespace()
            || matches!(c, '/' | '?' | '#' | ':' | '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';')
    })
}

/// The path right after a matched host decides: only posts convert. The path
/// ends at the query/fragment or at a text boundary, so a `/status/` hiding
/// in a query string does not count.
fn segment_id(s: &str) -> Option<&str> {
    let end = s
        .find(|c: char| {
            c.is_whitespace()
                || matches!(c, '/' | '?' | '#' | '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';')
        })
        .unwrap_or(s.len());
    let id = &s[..end];
    (!id.is_empty()
        && id.chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-'))
    .then_some(id)
}

/// Extracts the video id from whatever follows a YouTube host: a Shorts id,
/// a `watch?v=` id, or the single-segment id of a `youtu.be` link. The
/// returned id keeps its original case (ids are case-sensitive).
fn youtube_id<'a>(rest_lower: &str, rest: &'a str, host: &str) -> Option<&'a str> {
    if host == "youtu.be" {
        return rest.strip_prefix('/').and_then(segment_id);
    }
    if rest_lower.starts_with("/shorts/") {
        return segment_id(&rest["/shorts/".len()..]);
    }
    if rest_lower.starts_with("/watch?") {
        let query = &rest["/watch?".len()..];
        let end = query
            .find(|c: char| {
                c.is_whitespace()
                    || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';')
            })
            .unwrap_or(query.len());
        return query[..end].split('&').find_map(|part| {
            (part.len() > 2 && part[..2].eq_ignore_ascii_case("v=")).then_some(&part[2..])
        });
    }
    None
}

fn path_is_post(rest: &str, network: Network, host: &str) -> bool {
    if network == Network::TikTok && (host.starts_with("vm.") || host.starts_with("vt.")) {
        // Short links: a single code segment and nothing else.
        return rest.starts_with('/') && {
            let body = rest[1..].strip_suffix('/').unwrap_or(&rest[1..]);
            !body.is_empty()
                && !body.contains('/')
                && body
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
        };
    }
    if !rest.starts_with('/') {
        return false;
    }
    let end = rest
        .find(|c: char| {
            c.is_whitespace()
                || matches!(c, '?' | '#' | '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';')
        })
        .unwrap_or(rest.len());
    let path = &rest[..end];
    let seg_after = |needle: &str| -> bool {
        path.find(needle).is_some_and(|idx| {
            path[idx + needle.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-')
        })
    };
    match network {
        Network::X => path.contains("/status/"),
        Network::Instagram => path.contains("/reel/") || path.contains("/p/"),
        Network::YouTube => false,
        Network::Bluesky => {
            path.starts_with("/profile/") && path.contains("/post/") && seg_after("/post/")
        }
        Network::TikTok => path.starts_with("/@") && (seg_after("/video/") || seg_after("/photo/")),
        Network::Reddit => seg_after("/comments/") || seg_after("/s/"),
        Network::Facebook => {
            if seg_after("/reel/") || seg_after("/videos/") || seg_after("/share/") {
                return true;
            }
            if !rest.starts_with("/watch") {
                return false;
            }
            let query = rest.find('?').map_or("", |i| &rest[i + 1..]);
            let qend = query
                .find(|c: char| {
                    c.is_whitespace()
                        || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';' | '#')
                })
                .unwrap_or(query.len());
            query[..qend]
                .split('&')
                .any(|p| p.len() > 2 && p.get(..2).is_some_and(|pre| pre.eq_ignore_ascii_case("v=")))
        }
    }
}
fn convert_inner(text: &str) -> Converted {
    let lower = text.to_ascii_lowercase();
    let mut out = Converted {
        text: String::with_capacity(text.len()),
        x: 0,
        instagram: 0,
        youtube: 0,
        bluesky: 0,
        tiktok: 0,
        facebook: 0,
        reddit: 0,
        last_network: None,
    };
    let mut copied = 0;
    let mut i = 0;
    while i < lower.len() {
        // YouTube rewrites the whole link to a direct file URL, so it is
        // handled before the host-swap replacements below. The file host
        // is Koutube's Invidious backend: posting the direct mp4 makes
        // Discord/Telegram play it without the fixer page in between.
        let mut yt_id: Option<&str> = None;
        for &host in &YT_HOSTS {
            if !lower[i..].starts_with(host) {
                continue;
            }
            let end = i + host.len();
            if prev_ok(text[..i].chars().next_back())
                && next_ok(text[end..].chars().next())
            {
                if let Some(id) = youtube_id(&lower[end..], &text[end..], host) {
                    yt_id = Some(id);
                    break;
                }
            }
        }
        if let Some(id) = yt_id {
            let url_end = i
                + text[i..]
                    .find(|c: char| {
                        c.is_whitespace()
                            || matches!(c, '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ',' | ';')
                    })
                    .unwrap_or(text.len() - i);
            out.text.push_str(&text[copied..i]);
            out.text.push_str("iv.igerman.cc/latest_version?id=");
            out.text.push_str(id);
            out.text.push_str("&itag=18&local=true");
            out.youtube += 1;
            out.last_network = Some(Network::YouTube);
            i = url_end;
            copied = i;
            continue;
        }
        let matched = REPLACEMENTS.iter().find(|&&(from, _, network)| {
            lower[i..].starts_with(from) && {
                let end = i + from.len();
                prev_ok(text[..i].chars().next_back())
                    && next_ok(text[end..].chars().next())
                    && path_is_post(&lower[end..], network, from)
            }
        });
        match matched {
            Some(&(from, to, network)) => {
                out.text.push_str(&text[copied..i]);
                out.text.push_str(to);
                match network {
                    Network::X => out.x += 1,
                    Network::Instagram => out.instagram += 1,
                    Network::YouTube => out.youtube += 1,
                    Network::Bluesky => out.bluesky += 1,
                    Network::TikTok => out.tiktok += 1,
                    Network::Facebook => out.facebook += 1,
                    Network::Reddit => out.reddit += 1,
                }
                out.last_network = Some(network);
                i += from.len();
                copied = i;
            }
            None => i += text[i..].chars().next().map_or(1, char::len_utf8),
        }
    }
    out.text.push_str(&text[copied..]);
    out
}

/// Replaces every recognized post link in `text`. Look-alikes
/// (`x.com.evil.com`, `notx.com`, already-fixed hosts) and non-post pages
/// (profiles, home) are left exactly as they were.
pub fn convert_links(text: &str) -> String {
    convert_inner(text).text
}

/// Loop guard: our own write must not be re-processed, and the clipboard
/// content that already existed at startup is left untouched.
#[derive(Default)]
struct WatcherState {
    last_seen: Option<String>,
    last_written: Option<String>,
    last_sequence: u32,
}

impl WatcherState {
    fn prime(&mut self, text: Option<String>, sequence: u32) {
        // Only the sequence is consumed here: pre-existing content stays
        // untouched, but deliberately re-copying it later is processed.
        self.last_seen = text;
        self.last_sequence = sequence;
    }

    /// Returns `Some(converted)` only when the clipboard changed to new text
    /// that converts. While paused it still tracks what was seen, so resuming
    /// never converts content copied during the pause.
    fn on_clipboard(&mut self, text: &str, active: bool) -> Option<Converted> {
        if self.last_written.as_deref() == Some(text) {
            self.last_seen = Some(text.to_owned());
            return None;
        }
        // No content-equality shortcut here: the caller gates on the
        // clipboard sequence, so identical re-copies still reach this.
        self.last_seen = Some(text.to_owned());
        if !active {
            return None;
        }
        let converted = convert_inner(text);
        if converted.text == text {
            return None;
        }
        self.last_written = Some(converted.text.clone());
        self.last_seen = Some(converted.text.clone());
        Some(converted)
    }
}

fn read_clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

fn write_clipboard(text: &str) {
    // shortcut: set_text replaces the whole clipboard as plain text; fine for
    // copied links, and the pause button covers text you do not want touched.
    let _ = arboard::Clipboard::new().and_then(|mut cb| cb.set_text(text.to_owned()));
}

fn open_discord() {
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", "discord://"])
            .spawn();
    }
}

/// Lifetime counters only: total and per network. Never stores links.
#[derive(Clone, Debug, Default, PartialEq)]
struct Stats {
    total: u64,
    x: u64,
    instagram: u64,
    youtube: u64,
    bluesky: u64,
    tiktok: u64,
    facebook: u64,
    reddit: u64,
}

impl Stats {
    fn count(&self, network: Network) -> u64 {
        match network {
            Network::X => self.x,
            Network::Instagram => self.instagram,
            Network::YouTube => self.youtube,
            Network::Bluesky => self.bluesky,
            Network::TikTok => self.tiktok,
            Network::Facebook => self.facebook,
            Network::Reddit => self.reddit,
        }
    }

    fn add(&mut self, converted: &Converted) {
        self.x += converted.x;
        self.instagram += converted.instagram;
        self.youtube += converted.youtube;
        self.bluesky += converted.bluesky;
        self.tiktok += converted.tiktok;
        self.facebook += converted.facebook;
        self.reddit += converted.reddit;
        self.total += converted.x
            + converted.instagram
            + converted.youtube
            + converted.bluesky
            + converted.tiktok
            + converted.facebook
            + converted.reddit;
    }

}

fn stats_path() -> std::path::PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("LinkFixer").join("counts.json")
}

fn parse_stats(json: &str) -> Stats {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else {
        return Stats::default();
    };
    let n = |key: &str| v[key].as_u64().unwrap_or(0);
    Stats {
        total: n("total"),
        x: n("x"),
        instagram: n("instagram"),
        youtube: n("youtube"),
        bluesky: n("bluesky"),
        tiktok: n("tiktok"),
        facebook: n("facebook"),
        reddit: n("reddit"),
    }
}

fn load_stats() -> Stats {
    std::fs::read_to_string(stats_path())
        .map(|s| parse_stats(&s))
        .unwrap_or_default()
}

fn save_stats(stats: &Stats) {
    let path = stats_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let json = serde_json::json!({
        "total": stats.total,
        "x": stats.x,
        "instagram": stats.instagram,
        "youtube": stats.youtube,
        "bluesky": stats.bluesky,
        "tiktok": stats.tiktok,
        "facebook": stats.facebook,
        "reddit": stats.reddit,
    });
    let _ = std::fs::write(path, json.to_string());
}


/// The one and only persistence: HKCU\...\Run\LinkFixer, set only when the
/// user flips the "Iniciar con Windows" switch on. No admin rights needed.
#[cfg(windows)]
mod autostart {
    use std::io;
    use winreg::{RegKey, enums::*};

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const NAME: &str = "LinkFixer";

    pub fn enabled() -> bool {
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(RUN_KEY)
            .and_then(|key| key.get_value::<String, _>(NAME))
            .is_ok_and(|value| value.contains("--background"))
    }

    pub fn set(on: bool) -> io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if on {
            let exe = std::env::current_exe()?;
            let key = hkcu.open_subkey_with_flags(RUN_KEY, KEY_WRITE)?;
            key.set_value(NAME, &format!("\"{}\" --background", exe.display()))
        } else {
            let key = hkcu.open_subkey_with_flags(RUN_KEY, KEY_WRITE)?;
            match key.delete_value(NAME) {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e),
            }
        }
    }
}

#[cfg(not(windows))]
mod autostart {
    use std::io;
    pub fn enabled() -> bool {
        false
    }
    pub fn set(_on: bool) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "solo Windows"))
    }
}


struct TrayHandles {
    _icon: tray_icon::TrayIcon, // kept alive for the app's lifetime; never read directly
    pause_item: tray_icon::menu::CheckMenuItem,
    auto_item: tray_icon::menu::CheckMenuItem,
    open_id: tray_icon::menu::MenuId,
    pause_id: tray_icon::menu::MenuId,
    auto_id: tray_icon::menu::MenuId,
    quit_id: tray_icon::menu::MenuId,
}

/// GPUI 0.3 has no hide/show for a single window, so closing to the tray
/// hides our own window with Win32 directly. Lookup by title each time:
/// closing/restoring are rare events, and no handle has to be cached.
#[cfg(windows)]
mod winvis {
    use std::ffi::c_void;

    extern "system" {
        fn FindWindowW(class_name: *const u16, window_name: *const u16) -> *mut c_void;
        fn ShowWindow(hwnd: *mut c_void, cmd_show: i32) -> i32;
        fn SetForegroundWindow(hwnd: *mut c_void) -> i32;
        fn GetClipboardSequenceNumber() -> u32;
    }

    /// Bumps on every clipboard change by any app, even when the new
    /// content is identical to the old one. That is what lets a re-copy
    /// of the same link be processed again.
    pub fn clipboard_sequence() -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    pub fn find(title: &str) -> Option<isize> {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let hwnd = unsafe { FindWindowW(std::ptr::null(), wide.as_ptr()) };
        (!hwnd.is_null()).then_some(hwnd as isize)
    }

    pub fn hide(hwnd: isize) {
        unsafe { ShowWindow(hwnd as *mut c_void, 0) }; // SW_HIDE
    }

    pub fn show(hwnd: isize) {
        unsafe { ShowWindow(hwnd as *mut c_void, 5) }; // SW_SHOW
        unsafe { SetForegroundWindow(hwnd as *mut c_void) };
    }
}

/// Non-Windows fallback: no OS clipboard sequence, so report a fresh
/// value on every poll and let the content guards dedupe.
#[cfg(not(windows))]
mod winvis_stub_seq {
    use std::sync::atomic::{AtomicU32, Ordering};
    static SEQ: AtomicU32 = AtomicU32::new(0);
    pub fn next() -> u32 {
        SEQ.fetch_add(1, Ordering::SeqCst)
    }
}

#[cfg(not(windows))]
fn clipboard_sequence() -> u32 {
    winvis_stub_seq::next()
}

#[cfg(windows)]
use winvis::clipboard_sequence;

/// Hides our window completely (no taskbar button); the app keeps running
/// in the tray. Falls back to minimizing where hiding is unavailable.
fn hide_to_tray(window: &mut Window) {
    #[cfg(windows)]
    if let Some(hwnd) = winvis::find("LinkFixer") {
        winvis::hide(hwnd);
        return;
    }
    window.minimize_window();
}

fn build_menu(
    autostart_on: bool,
    paused: bool,
    update_tag: Option<&str>,
) -> (
    tray_icon::menu::Menu,
    tray_icon::menu::CheckMenuItem,
    tray_icon::menu::CheckMenuItem,
) {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    let menu = Menu::new();
    if let Some(tag) = update_tag {
        let upd = MenuItem::with_id("update", format!("Actualizar a {tag}"), true, None);
        let _ = menu.append(&upd);
        let _ = menu.append(&PredefinedMenuItem::separator());
    }
    let open = MenuItem::with_id("open", "Abrir LinkFixer", true, None);
    let pause = CheckMenuItem::with_id("pause", "Pausado", paused, true, None);
    let auto = CheckMenuItem::with_id("auto", "Iniciar con Windows", autostart_on, true, None);
    let check = MenuItem::with_id("checkupdate", "Buscar actualizaciones…", true, None);
    let quit = MenuItem::with_id("quit", "Salir", true, None);
    let _ = menu.append(&open);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&pause);
    let _ = menu.append(&auto);
    let _ = menu.append(&check);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit);
    (menu, pause, auto)
}

fn build_tray(autostart_on: bool) -> Option<TrayHandles> {
    use tray_icon::menu::MenuId;

    let image = image::load_from_memory(include_bytes!("../assets/icon-256.png")).ok()?;
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let icon = tray_icon::Icon::from_rgba(rgba.into_raw(), width, height).ok()?;

    let (menu, pause, auto) = build_menu(autostart_on, false, None);

    let icon = tray_icon::TrayIconBuilder::new()
        .with_id("linkfixer")
        .with_tooltip("LinkFixer — enlaces para Discord")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_icon(icon)
        .build()
        .ok()?;

    Some(TrayHandles {
        _icon: icon,
        pause_item: pause,
        auto_item: auto,
        open_id: MenuId::from("open"),
        pause_id: MenuId::from("pause"),
        auto_id: MenuId::from("auto"),
        quit_id: MenuId::from("quit"),
    })
}
/// A newer release found on GitHub. Fetching it sends nothing personal:
/// a plain GET with a generic User-Agent, no id, no telemetry.
#[derive(Clone, Debug)]
struct ReleaseInfo {
    tag: String,
    version: (u64, u64, u64),
    asset_url: String,
    asset_size: Option<u64>,
    digest: Option<String>,
}

#[derive(Default)]
struct UpdateShared {
    latest: Option<ReleaseInfo>,
    force_check: bool,
}

fn version_tuple(tag: &str) -> (u64, u64, u64) {
    let clean = tag.trim().trim_start_matches('v');
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn current_version() -> (u64, u64, u64) {
    version_tuple(env!("CARGO_PKG_VERSION"))
}

const UPDATE_UA: &str = concat!(
    "LinkFixer/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/VuloB1/linkfixer)"
);

fn parse_release(json: &str) -> Result<ReleaseInfo, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let tag = v["tag_name"].as_str().ok_or("sin tag_name")?.to_owned();
    let assets = v["assets"].as_array().ok_or("sin assets")?;
    let asset = assets
        .iter()
        .find(|a| a["name"].as_str() == Some("LinkFixer-Setup.exe"))
        .ok_or("sin instalador en la release")?;
    Ok(ReleaseInfo {
        version: version_tuple(&tag),
        tag,
        asset_url: asset["browser_download_url"]
            .as_str()
            .ok_or("sin url de descarga")?
            .to_owned(),
        asset_size: asset["size"].as_u64(),
        digest: asset["digest"]
            .as_str()
            .map(|d| d.trim_start_matches("sha256:").to_owned()),
    })
}

fn fetch_latest() -> Result<ReleaseInfo, String> {
    let mut resp = ureq::get("https://api.github.com/repos/VuloB1/linkfixer/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", UPDATE_UA)
        .call()
        .map_err(|e| e.to_string())?;
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_release(&text)
}

/// Downloads the installer to a temp file and verifies it against the
/// size and SHA-256 digest published with the release. Runs only after
/// the user accepts the update.
fn download_installer(info: &ReleaseInfo) -> Result<std::path::PathBuf, String> {
    use std::io::Read;
    let mut resp = ureq::get(&info.asset_url)
        .header("User-Agent", UPDATE_UA)
        .call()
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    resp.body_mut()
        .as_reader()
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if let Some(size) = info.asset_size {
        if bytes.len() as u64 != size {
            return Err("descarga incompleta (tamano distinto)".into());
        }
    }
    if let Some(expected) = &info.digest {
        use sha2::{Digest, Sha256};
        let actual: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual != *expected {
            return Err("la descarga no coincide con el hash publicado".into());
        }
    }
    let path = std::env::temp_dir().join(format!(
        "LinkFixer-Setup-{}.exe",
        info.tag.trim_start_matches('v')
    ));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Checks shortly after startup and then every 6 hours. Failures are
/// silent and simply retry on the next cycle.
fn spawn_update_thread(shared: std::sync::Arc<std::sync::Mutex<UpdateShared>>) {
    std::thread::spawn(move || {
        let mut wait_secs = 10u64;
        loop {
            let mut slept = 0u64;
            while slept < wait_secs {
                std::thread::sleep(Duration::from_secs(1));
                slept += 1;
                if shared.lock().map(|s| s.force_check).unwrap_or(false) {
                    break;
                }
            }
            if let Ok(mut s) = shared.lock() {
                s.force_check = false;
            }
            if let Ok(info) = fetch_latest() {
                if let Ok(mut s) = shared.lock() {
                    s.latest = Some(info);
                }
            }
            wait_secs = 6 * 60 * 60;
        }
    });
}
const BG: u32 = 0x0a0d12;
const SURFACE: u32 = 0x11151c;
const SURFACE_HOVER: u32 = 0x161c25;
const BORDER: u32 = 0x1e2530;
const INK: u32 = 0xeaf0f5;
const MUTED: u32 = 0x8b98aa;
const ACCENT: u32 = 0x20e5dd;
const ACCENT_PRESS: u32 = 0x1bbeb8;
const ACCENT_INK: u32 = 0x05201e;
const DANGER: u32 = 0xff7a7a;
const AMBER: u32 = 0xf2c14e;

const ICON_MIN: &[u8] = include_bytes!("../assets/icons/minus.svg");
const ICON_CLOSE: &[u8] = include_bytes!("../assets/icons/x.svg");
const ICON_PAUSE: &[u8] = include_bytes!("../assets/icons/pause.svg");
const ICON_PLAY: &[u8] = include_bytes!("../assets/icons/play.svg");
const ICON_CLIPBOARD: &[u8] = include_bytes!("../assets/icons/clipboard.svg");
const ICON_COPY: &[u8] = include_bytes!("../assets/icons/copy.svg");
const ICON_SHARE: &[u8] = include_bytes!("../assets/icons/share-2.svg");
const ICON_LINK: &[u8] = include_bytes!("../assets/icons/link.svg");
const ICON_POWER: &[u8] = include_bytes!("../assets/icons/power.svg");

struct LinkFixer {
    active: bool,
    autostart_on: bool,
    auto_error: Option<String>,
    stats: Stats,
    last_network: Option<Network>,
    last_original: Option<String>,
    last_converted: Option<String>,
    convert_error: Option<String>,
    copy_note: Option<String>,
    window_handle: Option<AnyWindowHandle>,
    close_guard_registered: bool,
    update_available: Option<ReleaseInfo>,
    update_downloading: bool,
    update_started: bool,
    update_error: Option<String>,
    update_dismissed: Option<String>,
    _watcher: Task<()>,
}

impl LinkFixer {
    fn new(cx: &mut Context<Self>) -> Self {
        let autostart_on = autostart::enabled();
        let shared = std::sync::Arc::new(std::sync::Mutex::new(UpdateShared::default()));
        spawn_update_thread(shared.clone());
        let watcher = cx.spawn(async move |this, cx| {
            // The tray icon lives in this task for the app's whole lifetime.
            let mut tray = build_tray(autostart_on);
            let mut state = WatcherState::default();
            state.prime(read_clipboard(), clipboard_sequence()); // never touch what was already there
            let mut synced_pause: Option<bool> = None;
            let mut synced_auto: Option<bool> = None;
            let mut synced_update_tag: Option<String> = None;
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;

                let mut restore = false;
                let mut toggle_pause = false;
                let mut toggle_auto = false;
                let mut quit = false;
                let mut start_download = false;

                while let Ok(event) = tray_icon::TrayIconEvent::receiver().try_recv() {
                    match event {
                        tray_icon::TrayIconEvent::Click {
                            button: tray_icon::MouseButton::Left,
                            ..
                        }
                        | tray_icon::TrayIconEvent::DoubleClick {
                            button: tray_icon::MouseButton::Left,
                            ..
                        } => restore = true,
                        _ => {}
                    }
                }
                while let Ok(event) = tray_icon::menu::MenuEvent::receiver().try_recv() {
                    if let Some(tray) = &tray {
                        if event.id == tray.open_id {
                            restore = true;
                        } else if event.id == tray.pause_id {
                            toggle_pause = true;
                        } else if event.id == tray.auto_id {
                            toggle_auto = true;
                        } else if event.id == tray.quit_id {
                            quit = true;
                        } else if event.id == tray_icon::menu::MenuId::from("update") {
                            start_download = true;
                        } else if event.id == tray_icon::menu::MenuId::from("checkupdate") {
                            if let Ok(mut s) = shared.lock() {
                                s.force_check = true;
                            }
                        }
                    }
                }

                let mut new_update: Option<ReleaseInfo> = None;
                if let Ok(s) = shared.lock() {
                    if let Some(info) = &s.latest {
                        if info.version > current_version()
                            && synced_update_tag.as_ref() != Some(&info.tag)
                        {
                            new_update = Some(info.clone());
                        }
                    }
                }

                let mut want_download: Option<ReleaseInfo> = None;
                let updated = this.update(cx, |view, cx| {
                    if toggle_pause {
                        view.active = !view.active;
                    }
                    if toggle_auto {
                        view.toggle_autostart();
                    }
                    if restore {
                        view.restore_window(cx);
                    }
                    if quit {
                        FORCE_QUIT.store(true, Ordering::SeqCst);
                        cx.quit();
                    }
                    if let Some(info) = &new_update {
                        view.update_available = Some(info.clone());
                    }
                    if start_download {
                        view.update_downloading = true;
                        view.update_error = None;
                    }
                    if view.update_downloading && !view.update_started {
                        view.update_started = true;
                        want_download = view.update_available.clone();
                    }
                    let seq = clipboard_sequence();
                    if seq != state.last_sequence {
                        state.last_sequence = seq;
                        if let Some(text) = read_clipboard() {
                            if let Some(converted) = state.on_clipboard(&text, view.active) {
                                write_clipboard(&converted.text);
                                state.last_sequence = clipboard_sequence();
                                view.apply_converted(text, converted);
                                cx.notify();
                            }
                        }
                    }
                    (view.active, view.autostart_on)
                });

                match updated {
                    Ok((active, auto)) => {
                        if let Some(tray) = &mut tray {
                            if synced_pause != Some(active) {
                                tray.pause_item.set_checked(!active);
                                synced_pause = Some(active);
                            }
                            if synced_auto != Some(auto) {
                                tray.auto_item.set_checked(auto);
                                synced_auto = Some(auto);
                            }
                        }
                        if let Some(info) = &new_update {
                            synced_update_tag = Some(info.tag.clone());
                            if let Some(tray) = &mut tray {
                                let (menu, pause_item, auto_item) =
                                    build_menu(auto, !active, Some(&info.tag));
                                tray.pause_item = pause_item;
                                tray.auto_item = auto_item;
                                synced_pause = None;
                                synced_auto = None;
                                let _ = tray._icon.set_menu(Some(Box::new(menu)));
                            }
                        }
                    }
                    Err(_) => break,
                }

                if let Some(info) = want_download {
                    let downloaded =
                        cx.background_spawn(async move { download_installer(&info) }).await;
                    match downloaded {
                        Ok(path) => {
                            let _ = std::process::Command::new(&path)
                                .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
                                .spawn();
                            let _ = this.update(cx, |_view, cx| {
                                FORCE_QUIT.store(true, Ordering::SeqCst);
                                cx.quit();
                            });
                            break;
                        }
                        Err(e) => {
                            let _ = this.update(cx, |view, cx| {
                                view.update_downloading = false;
                                view.update_started = false;
                                view.update_error = Some(e);
                                cx.notify();
                            });
                        }
                    }
                }
            }
        });
        Self {
            active: true,
            autostart_on,
            auto_error: None,
            stats: load_stats(),
            last_network: None,
            last_original: None,
            last_converted: None,
            convert_error: None,
            copy_note: None,
            window_handle: None,
            close_guard_registered: false,
            update_available: None,
            update_downloading: false,
            update_started: false,
            update_error: None,
            update_dismissed: None,
            _watcher: watcher,
        }
    }

    fn apply_converted(&mut self, original: String, converted: Converted) {
        self.stats.add(&converted);
        save_stats(&self.stats);
        self.last_network = converted.last_network;
        self.last_converted = Some(converted.text);
        self.last_original = Some(original);
        self.convert_error = None;
        self.copy_note = None;
    }

    fn convert_from_clipboard(&mut self) {
        let Some(text) = read_clipboard() else {
            self.convert_error = Some("El portapapeles está vacío.".into());
            self.copy_note = None;
            return;
        };
        let converted = convert_inner(&text);
        if converted.text == text {
            self.convert_error = Some(
                "Solo se convierten posts y videos de X, Instagram, YouTube, Bluesky, TikTok, Facebook y Reddit."
                    .into(),
            );
            self.copy_note = None;
            return;
        }
        write_clipboard(&converted.text);
        self.apply_converted(text, converted);
    }

    fn copy_again(&mut self) {
        if let Some(fixed) = &self.last_converted {
            write_clipboard(fixed);
            self.copy_note = Some("Link copiado de nuevo.".into());
        }
    }

    fn share_discord(&mut self) {
        if let Some(fixed) = &self.last_converted {
            write_clipboard(fixed);
            open_discord();
            self.copy_note = Some("Copiado. Pégalo en Discord.".into());
        }
    }
    fn restore_window(&self, cx: &mut Context<Self>) {
        #[cfg(windows)]
        if let Some(hwnd) = winvis::find("LinkFixer") {
            winvis::show(hwnd);
            return;
        }
        if let Some(handle) = &self.window_handle {
            let _ = handle.update(cx, |_view, window, _cx| {
                window.activate_window();
            });
        }
    }

    fn toggle_autostart(&mut self) {
        match autostart::set(!self.autostart_on) {
            Ok(()) => {
                self.autostart_on = !self.autostart_on;
                self.auto_error = None;
            }
            Err(_) => {
                self.auto_error =
                    Some("No se pudo guardar el ajuste. Revisa los permisos e inténtalo otra vez.".into());
            }
        }
    }
}

impl Render for LinkFixer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.close_guard_registered {
            self.close_guard_registered = true;
            window.on_window_should_close(cx, |window, _cx| {
                if FORCE_QUIT.load(Ordering::SeqCst) {
                    true
                } else {
                    hide_to_tray(window);
                    false
                }
            });
        }

        let converted = self.last_converted.is_some() && self.convert_error.is_none();
        let status = if !self.active {
            ("En pausa", AMBER)
        } else {
            ("Vigilando", ACCENT)
        };

        let result = if let Some(err) = &self.convert_error {
            div()
                .flex()
                .items_start()
                .gap_2()
                .child(icon(ICON_LINK, DANGER))
                .child(div().text_sm().text_color(rgb(DANGER)).child(err.clone()))
        } else if converted {
            let fixed = trunc(self.last_converted.as_deref().unwrap_or(""), 48);
            let platform = self.last_network.map(|n| n.label()).unwrap_or("");
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .text_sm()
                        .font_family("Consolas")
                        .text_color(rgb(INK))
                        .child(fixed),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(SURFACE_HOVER))
                                .text_xs()
                                .text_color(rgb(ACCENT))
                                .child(platform),
                        )
                        .when_some(self.copy_note.clone(), |this, note| {
                            this.child(div().text_xs().text_color(rgb(MUTED)).child(note))
                        }),
                )
        } else {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(icon(ICON_LINK, MUTED))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_sm().text_color(rgb(INK)).child("Copia un post o un video"))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child("El enlace arreglado aparece aquí"),
                        ),
                )
        };

        let banner = self.update_available.as_ref().map(|info| {
            let tag = info.tag.clone();
            let downloading = self.update_downloading;
            div()
                .w_full()
                .px_3()
                .py_2()
                .rounded_lg()
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(rgb(ACCENT))
                .flex()
                .items_center()
                .justify_between()
                .child(div().text_xs().child(format!("Nueva versión {tag}")))
                .child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(ACCENT))
                                .text_color(rgb(ACCENT_INK))
                                .text_xs()
                                .cursor_pointer()
                                .when(!downloading, |this| {
                                    this.on_mouse_up(
                                        gpui::MouseButton::Left,
                                        cx.listener(|this, _e, _w, cx| {
                                            this.update_downloading = true;
                                            this.update_error = None;
                                            cx.notify();
                                        }),
                                    )
                                })
                                .child(if downloading { "…" } else { "Actualizar" }),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_1()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .cursor_pointer()
                                .on_mouse_up(
                                    gpui::MouseButton::Left,
                                    cx.listener({
                                        let tag = tag.clone();
                                        move |this, _e, _w, cx| {
                                            this.update_dismissed = Some(tag.clone());
                                            this.update_available = None;
                                            cx.notify();
                                        }
                                    }),
                                )
                                .child("Luego"),
                        ),
                )
        });

        let auto_error = self
            .auto_error
            .as_ref()
            .map(|e| div().text_xs().text_color(rgb(AMBER)).child(e.clone()));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(INK))
            .child(titlebar())
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .px_4()
                    .pt_3()
                    .pb_4()
                    .when_some(banner, |this, b| this.child(b))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div()
                                            .w_2()
                                            .h_2()
                                            .rounded_full()
                                            .bg(rgb(status.1))
                                            .flex_none(),
                                    )
                                    .child(div().text_sm().child(status.0)),
                            )
                            .child(
                                ghost_btn(
                                    if self.active { ICON_PAUSE } else { ICON_PLAY },
                                    if self.active { "Pausar" } else { "Reanudar" },
                                )
                                .on_mouse_up(
                                    gpui::MouseButton::Left,
                                    cx.listener(|this, _e, _w, cx| {
                                        this.active = !this.active;
                                        cx.notify();
                                    }),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .min_h(px(72.))
                            .px_3()
                            .py_3()
                            .rounded_lg()
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(result),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                action_btn(ICON_CLIPBOARD, "Del portapapeles", false)
                                    .flex_1()
                                    .on_mouse_up(
                                    gpui::MouseButton::Left,
                                    cx.listener(|this, _e, _w, cx| {
                                        this.convert_from_clipboard();
                                        cx.notify();
                                    }),
                                ),
                            )
                            .when(converted, |this| {
                                this.child(
                                    action_btn(ICON_COPY, "Copiar", false).on_mouse_up(
                                        gpui::MouseButton::Left,
                                        cx.listener(|this, _e, _w, cx| {
                                            this.copy_again();
                                            cx.notify();
                                        }),
                                    ),
                                )
                                .child(
                                    action_btn(ICON_SHARE, "Discord", true).on_mouse_up(
                                        gpui::MouseButton::Left,
                                        cx.listener(|this, _e, _w, cx| {
                                            this.share_discord();
                                            cx.notify();
                                        }),
                                    ),
                                )
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .px_3()
                            .py_3()
                            .rounded_lg()
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .items_end()
                                    .justify_between()
                                    .w_full()
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(rgb(MUTED))
                                            .child("Links arreglados"),
                                    )
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(self.stats.total.to_string()),
                                    ),
                            )
                            .child(stat_grid(&self.stats)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .w_full()
                            .h(px(32.))
                            .px_2()
                            .rounded_lg()
                            .cursor_pointer()
                            .hover(|s| s.bg(rgb(SURFACE_HOVER)))
                            .on_mouse_up(
                                gpui::MouseButton::Left,
                                cx.listener(|this, _e, _w, cx| {
                                    this.toggle_autostart();
                                    cx.notify();
                                }),
                            )
                            .child(div().text_sm().child("Iniciar con Windows"))
                            .child(toggle_switch(self.autostart_on)),
                    )
                    .when_some(auto_error, |this, e| this.child(e))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .w_full()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Cerrar deja la app en la bandeja"),
                            )
                            .child(
                                ghost_btn(ICON_POWER, "Salir").on_mouse_up(
                                    gpui::MouseButton::Left,
                                    cx.listener(|_this, _e, _w, cx| {
                                        FORCE_QUIT.store(true, Ordering::SeqCst);
                                        cx.quit();
                                    }),
                                ),
                            ),
                    ),
            )
    }
}

fn titlebar() -> gpui::Div {
    div()
        .w_full()
        .h(px(40.))
        .px_3()
        .flex()
        .items_center()
        .bg(rgb(SURFACE))
        .border_b_1()
        .border_color(rgb(BORDER))
        .child(
            div()
                .id("title-drag")
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .gap_2()
                .window_control_area(WindowControlArea::Drag)
                .child(img("mark.png").w_5().h_5().flex_none())
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("LinkFixer"),
                ),
        )
        .child(
            div()
                .id("title-min")
                .w(px(40.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(SURFACE_HOVER)))
                .window_control_area(WindowControlArea::Min)
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    |_e, window, _cx| window.minimize_window(),
                )
                .child(icon(ICON_MIN, MUTED)),
        )
        .child(
            div()
                .id("title-close")
                .w(px(40.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .hover(|s| s.bg(rgb(0x3a1d22)))
                .window_control_area(WindowControlArea::Close)
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    |_e, window, _cx| hide_to_tray(window),
                )
                .child(icon(ICON_CLOSE, MUTED)),
        )
}

fn icon(data: &'static [u8], color: u32) -> impl IntoElement {
    svg()
        .data(data)
        .w(px(16.))
        .h(px(16.))
        .flex_none()
        .text_color(rgb(color))
}

fn action_btn(icon_data: &'static [u8], label: &'static str, primary: bool) -> gpui::Div {
    let ink = if primary { ACCENT_INK } else { INK };
    div()
        .h(px(36.))
        .px_3()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .rounded_lg()
        .text_sm()
        .cursor_pointer()
        .when(primary, |this| {
            this.bg(rgb(ACCENT))
                .text_color(rgb(ACCENT_INK))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(|s| s.bg(rgb(ACCENT_PRESS)))
        })
        .when(!primary, |this| {
            this.bg(rgb(SURFACE))
                .border_1()
                .border_color(rgb(BORDER))
                .hover(|s| s.bg(rgb(SURFACE_HOVER)))
        })
        .child(icon(icon_data, ink))
        .child(label)
}

fn ghost_btn(icon_data: &'static [u8], label: &'static str) -> gpui::Div {
    div()
        .h(px(32.))
        .px_2()
        .flex()
        .items_center()
        .gap_2()
        .rounded_lg()
        .text_sm()
        .text_color(rgb(INK))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(SURFACE_HOVER)))
        .child(icon(icon_data, MUTED))
        .child(label)
}

fn stat_grid(stats: &Stats) -> gpui::Div {
    let mut grid = div().flex().flex_col().gap_1();
    for pair in Network::ALL.chunks(2) {
        let mut row = div().flex().gap_3().w_full();
        for network in pair {
            row = row.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(network.label()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_family("Consolas")
                            .text_color(rgb(if stats.count(*network) > 0 {
                                ACCENT
                            } else {
                                MUTED
                            }))
                            .child(stats.count(*network).to_string()),
                    ),
            );
        }
        if pair.len() == 1 {
            row = row.child(div().flex_1());
        }
        grid = grid.child(row);
    }
    grid
}

fn trunc(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        format!("{}…", s.chars().take(max.saturating_sub(1)).collect::<String>())
    }
}

fn toggle_switch(on: bool) -> gpui::Div {
    div()
        .w_11()
        .h_6()
        .px_1()
        .flex()
        .items_center()
        .rounded_full()
        .bg(rgb(if on { ACCENT } else { SURFACE_HOVER }))
        .border_1()
        .border_color(rgb(BORDER))
        .flex_none()
        .when(on, |this| this.justify_end())
        .when(!on, |this| this.justify_start())
        .child(
            div()
                .w_4()
                .h_4()
                .rounded_full()
                .bg(rgb(if on { ACCENT_INK } else { MUTED })),
        )
}

fn main() {
    let background = std::env::args().any(|a| a == "--background");
    application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(400.), px(468.)), cx);
            cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions {
                        title: Some("LinkFixer".into()),
                        appears_transparent: true,
                        ..Default::default()
                    }),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    show: !background,
                    is_resizable: false,
                    is_minimizable: true,
                    ..Default::default()
                },
                move |window, cx| {
                    // X always minimizes to the tray; only FORCE_QUIT closes.
                    window.on_window_should_close(cx, |window, _cx| {
                        if FORCE_QUIT.load(Ordering::SeqCst) {
                            true
                        } else {
                            hide_to_tray(window);
                            false
                        }
                    });
                    let handle = window.window_handle();
                    let entity = cx.new(LinkFixer::new);
                    let _ = entity.update(cx, |view, _cx| {
                        view.window_handle = Some(handle);
                    });
                    entity
                },
            )
            .detach_and_log_err(cx);
            if !background {
                cx.activate(true);
            }
        });
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_x_and_twitter() {
        assert_eq!(
            convert_links("https://x.com/user/status/123"),
            "https://vxtwitter.com/user/status/123"
        );
        assert_eq!(
            convert_links("https://twitter.com/user/status/123"),
            "https://vxtwitter.com/user/status/123"
        );
        assert_eq!(
            convert_links("https://mobile.twitter.com/user/status/1"),
            "https://vxtwitter.com/user/status/1"
        );
    }

    #[test]
    fn converts_instagram_keeping_query() {
        assert_eq!(
            convert_links("https://www.instagram.com/reel/ABC/?igsh=xyz"),
            "https://kkinstagram.com/reel/ABC/?igsh=xyz"
        );
        assert_eq!(
            convert_links("instagram.com/p/ABC/"),
            "kkinstagram.com/p/ABC/"
        );
    }

    #[test]
    fn converts_inside_text_and_ignores_case() {
        assert_eq!(
            convert_links("mira HTTPS://WWW.X.COM/u/status/1 please"),
            "mira HTTPS://vxtwitter.com/u/status/1 please"
        );
        assert_eq!(
            convert_links("x.com/u/status/1 and instagram.com/reel/X/"),
            "vxtwitter.com/u/status/1 and kkinstagram.com/reel/X/"
        );
    }

    #[test]
    fn leaves_lookalikes_and_fixed_links_alone() {
        for s in [
            "https://x.com.evil.com/u/status/1",
            "https://notx.com/u",
            "https://fake-x.com/u",
            "https://vxtwitter.com/u/status/1",
            "https://kkinstagram.com/reel/X/",
            "texto sin enlaces",
            "",
        ] {
            assert_eq!(convert_links(s), s, "should not touch: {s}");
        }
    }

    #[test]
    fn watcher_converts_once_and_ignores_its_own_write() {
        let mut w = WatcherState::default();
        w.prime(Some("previo".into()), 0);
        assert_eq!(w.on_clipboard("previo", true), None);
        let out = w.on_clipboard("https://x.com/u/status/1", true).unwrap();
        assert_eq!(out.text, "https://vxtwitter.com/u/status/1");
        assert_eq!((out.x, out.instagram), (1, 0));
        // our own write comes back on the next poll: ignore it
        assert_eq!(w.on_clipboard(&out.text, true), None);
        // copying the original again later converts again
        assert!(w.on_clipboard("https://x.com/u/status/1", true).is_some());
    }


    #[test]
    fn watcher_paused_skips_until_recopied() {
        // The loop consumes clipboard sequences while paused, so stale
        // content is never converted on resume; an explicit re-copy is.
        let mut w = WatcherState::default();
        assert_eq!(w.on_clipboard("https://x.com/u/status/9", false), None);
        assert!(w.on_clipboard("https://x.com/u/status/9", true).is_some());
    }

    #[test]
    fn only_posts_convert() {
        for s in [
            "https://x.com/elonmusk",
            "https://twitter.com/elonmusk",
            "https://x.com/home",
            "https://x.com/user?next=/status/1",
            "https://instagram.com/username/",
            "https://instagram.com/stories/username/1/",
        ] {
            assert_eq!(convert_links(s), s, "should not convert: {s}");
        }
        assert_eq!(
            convert_links("https://x.com/user/status/1/photo/1"),
            "https://vxtwitter.com/user/status/1/photo/1"
        );
        assert_eq!(
            convert_links("https://x.com/i/status/99"),
            "https://vxtwitter.com/i/status/99"
        );
        assert_eq!(
            convert_links("https://instagram.com/p/ABC123/"),
            "https://kkinstagram.com/p/ABC123/"
        );
    }

    #[test]
    fn counts_per_network() {
        let c = convert_inner("x.com/a/status/1 e instagram.com/reel/X/ y x.com/b/status/2");
        assert_eq!((c.x, c.instagram), (2, 1));
        assert_eq!(c.last_network, Some(Network::X));
    }

    #[test]
    fn only_youtube_videos_convert() {
        assert_eq!(
            convert_links("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            "https://iv.igerman.cc/latest_version?id=dQw4w9WgXcQ&itag=18&local=true"
        );
        assert_eq!(
            convert_links("https://youtube.com/shorts/ABC123xyz"),
            "https://iv.igerman.cc/latest_version?id=ABC123xyz&itag=18&local=true"
        );
        assert_eq!(
            convert_links("https://m.youtube.com/shorts/ABC123xyz"),
            "https://iv.igerman.cc/latest_version?id=ABC123xyz&itag=18&local=true"
        );
        assert_eq!(
            convert_links("https://youtu.be/dQw4w9WgXcQ?si=xyz"),
            "https://iv.igerman.cc/latest_version?id=dQw4w9WgXcQ&itag=18&local=true"
        );
        assert_eq!(
            convert_links("https://music.youtube.com/watch?v=dQw4w9WgXcQ"),
            "https://iv.igerman.cc/latest_version?id=dQw4w9WgXcQ&itag=18&local=true"
        );
        assert_eq!(
            convert_links("mira youtube.com/shorts/ABC123xyz ahora"),
            "mira iv.igerman.cc/latest_version?id=ABC123xyz&itag=18&local=true ahora"
        );
        for s in [
            "https://youtube.com/@canal/videos",
            "https://youtube.com/feed/trending",
            "https://youtube.com/playlist?list=PL123",
            "https://www.youtube.com/watch",
            "https://koutube.com/watch?v=dQw4w9WgXcQ",
            "https://iv.igerman.cc/latest_version?id=dQw4w9WgXcQ&itag=18&local=true",
        ] {
            assert_eq!(convert_links(s), s, "should not convert: {s}");
        }
        let c = convert_inner("youtube.com/shorts/A1 youtu.be/B2");
        assert_eq!(c.youtube, 2);
    }
    #[cfg(windows)]
    #[test]
    fn only_new_networks_convert() {
        assert_eq!(
            convert_links("https://bsky.app/profile/user.bsky.social/post/3abcXYZ"),
            "https://fxbsky.app/profile/user.bsky.social/post/3abcXYZ"
        );
        assert_eq!(
            convert_links("https://www.tiktok.com/@user/video/7374281606946671904"),
            "https://www.tiktokfix.com/@user/video/7374281606946671904"
        );
        assert_eq!(
            convert_links("https://vm.tiktok.com/AbC123xY/"),
            "https://vm.tiktokfix.com/AbC123xY/"
        );
        assert_eq!(
            convert_links("https://vt.tiktok.com/ZSGPyTjHB/"),
            "https://vt.tiktokfix.com/ZSGPyTjHB/"
        );
        assert_eq!(
            convert_links("https://www.facebook.com/reel/2507028169813716"),
            "https://embeds.now/facebook.com/reel/2507028169813716"
        );
        assert_eq!(
            convert_links("https://www.facebook.com/watch/?v=2507028169813716"),
            "https://embeds.now/facebook.com/watch/?v=2507028169813716"
        );
        assert_eq!(
            convert_links("https://www.facebook.com/share/v/1FHuYwMnv6/"),
            "https://embeds.now/facebook.com/share/v/1FHuYwMnv6/"
        );
        for s in [
            "https://bsky.app/profile/user.bsky.social",
            "https://www.tiktok.com/@user",
            "https://www.facebook.com/nasa",
            "https://fxbsky.app/profile/user.bsky.social/post/3abcXYZ",
            "https://www.tiktokfix.com/@user/video/123",
        ] {
            assert_eq!(convert_links(s), s, "should not convert: {s}");
        }
        let c =
            convert_inner("bsky.app/profile/u.bsky.social/post/aaa tiktok.com/@u/video/111 facebook.com/reel/222");
        assert_eq!((c.bluesky, c.tiktok, c.facebook), (1, 1, 1));
    }

    #[test]
    fn parses_release_and_versions() {
        assert!(version_tuple("v1.10.0") > version_tuple("1.9.9"));
        assert_eq!(version_tuple("v1.2.3-beta"), (1, 2, 3));
        assert!(version_tuple("v9.0.0") > current_version());
        let info = parse_release(
            r#"{"tag_name":"v1.2.0","assets":[{"name":"otro.zip","browser_download_url":"https://example.com/x.zip"},{"name":"LinkFixer-Setup.exe","browser_download_url":"https://example.com/LinkFixer-Setup.exe","size":123,"digest":"sha256:ab12"}]}"#,
        )
        .unwrap();
        assert_eq!(info.tag, "v1.2.0");
        assert_eq!(info.version, (1, 2, 0));
        assert_eq!(info.asset_url, "https://example.com/LinkFixer-Setup.exe");
        assert_eq!(info.asset_size, Some(123));
        assert_eq!(info.digest.as_deref(), Some("ab12"));
    }

    #[test]
    fn only_reddit_posts_convert() {
        assert_eq!(
            convert_links("https://www.reddit.com/r/ArgenGaming/comments/1yj8m4q/lograron_ejecutar_el_emulador_ps6sx2_dentro_de/"),
            "https://vxreddit.com/r/ArgenGaming/comments/1yj8m4q/lograron_ejecutar_el_emulador_ps6sx2_dentro_de/"
        );
        assert_eq!(
            convert_links("https://www.reddit.com/r/ArgenGaming/s/z7vTZpz9ut"),
            "https://vxreddit.com/r/ArgenGaming/s/z7vTZpz9ut"
        );
        assert_eq!(
            convert_links("https://www.reddit.com/r/PreguntasReddit/comments/1yln4kt/cu%C3%A1l_es_ese_secreto_que_te_llevar%C3%A1s_a_la_tumba/"),
            "https://vxreddit.com/r/PreguntasReddit/comments/1yln4kt/cu%C3%A1l_es_ese_secreto_que_te_llevar%C3%A1s_a_la_tumba/"
        );
        for s in [
            "https://www.reddit.com/r/PreguntasReddit/",
            "https://www.reddit.com/user/someone",
            "https://vxreddit.com/r/ArgenGaming/comments/1yj8m4q/x/",
        ] {
            assert_eq!(convert_links(s), s, "should not convert: {s}");
        }
        let c = convert_inner("reddit.com/r/a/comments/1x1/slug reddit.com/r/b/s/AbC123");
        assert_eq!(c.reddit, 2);
    }

    #[test]
    fn autostart_roundtrip() {
        autostart::set(true).unwrap();
        assert!(autostart::enabled());
        autostart::set(false).unwrap();
        assert!(!autostart::enabled());
    }

    #[test]
    fn stats_count_converted_links_only() {
        let mut stats = Stats::default();
        stats.add(&convert_inner(
            "x.com/a/status/1 e instagram.com/reel/X/ y youtube.com/shorts/A1",
        ));
        assert_eq!(stats.total, 3);
        assert_eq!((stats.x, stats.instagram, stats.youtube), (1, 1, 1));
        let parsed = parse_stats(
            r#"{"total":3,"x":1,"instagram":1,"youtube":1,"bluesky":0,"tiktok":0,"facebook":0,"reddit":0}"#,
        );
        assert_eq!(parsed, stats);
        assert_eq!(parse_stats("no-json"), Stats::default());
    }
}
