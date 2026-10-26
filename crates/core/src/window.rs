//! The window capability — see agent-docs/capabilities/window/. Options
//! (parsing, defaults, merging, what each platform does) are portable;
//! applying them to an NSWindow and measuring its chrome is `macos`.
//! Tauri's own window calls (theme, background colour, decorations,
//! dragging, full screen) are made by the app template's window.rs.

use std::time::Duration;

use serde::{Deserialize, Deserializer, Serialize};

#[derive(Debug, Clone, PartialEq)]
pub struct InvalidOptions(pub String);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleBarStyle {
    #[default]
    Standard,
    Transparent,
    Overlay,
    Hidden,
}

impl TitleBarStyle {
    /// Whether the page starts at the window's top, under where the bar would be.
    pub fn page_under_bar(self) -> bool {
        matches!(self, Self::Overlay | Self::Hidden)
    }

    pub fn supported(self) -> bool {
        cfg!(target_os = "macos") || matches!(self, Self::Standard | Self::Hidden)
    }
}

/// The bar heights macOS lays out itself, window buttons included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TitleBarSize {
    #[default]
    Standard,
    Medium,
    Large,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ButtonsPosition {
    pub left: f64,
    pub center_y: f64,
}

/// `null` → `Some(None)` (back to the default), absent → `None` (unchanged).
fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

/// `WindowOptions` in contract.ts: what package.json and setOptions() carry.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WindowOptions {
    #[serde(default, deserialize_with = "nullable")]
    pub title_bar_style: Option<Option<TitleBarStyle>>,
    #[serde(default, deserialize_with = "nullable")]
    pub title_bar_size: Option<Option<TitleBarSize>>,
    #[serde(default, deserialize_with = "nullable")]
    pub title_visible: Option<Option<bool>>,
    pub window_buttons: Option<ButtonsOptions>,
    #[serde(default, deserialize_with = "nullable")]
    pub appearance: Option<Option<Appearance>>,
    #[serde(default, deserialize_with = "nullable")]
    pub background_color: Option<Option<String>>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ButtonsOptions {
    #[serde(default, deserialize_with = "nullable")]
    pub close: Option<Option<bool>>,
    #[serde(default, deserialize_with = "nullable")]
    pub minimize: Option<Option<bool>>,
    #[serde(default, deserialize_with = "nullable")]
    pub zoom: Option<Option<bool>>,
    #[serde(default, deserialize_with = "nullable")]
    pub position: Option<Option<ButtonsPosition>>,
}

/// `ShowWhen` in contract.ts: when the window first appears at launch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShowWhen {
    #[default]
    Immediately,
    FirstPaint,
    ShowCalled,
}

impl ShowWhen {
    pub fn supported(self) -> bool {
        cfg!(target_os = "macos") || self == Self::Immediately
    }
}

/// package.json's keys that only apply at startup, so setOptions() refuses them.
const STARTUP_KEYS: [&str; 7] = ["showWhen", "showTimeout", "size", "minSize", "title", "tabFocus", "frameRate"];

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StartupKeys {
    show_when: Option<ShowWhen>,
    show_timeout: Option<f64>,
    size: Option<Size>,
    min_size: Option<Size>,
    title: Option<String>,
    tab_focus: Option<TabFocus>,
    frame_rate: Option<FrameRate>,
}

fn startup_keys(text: &str) -> Result<StartupKeys, InvalidOptions> {
    let Some(window) = package_window_options(text)? else { return Ok(StartupKeys::default()) };
    serde_json::from_value(window).map_err(|e| in_package(InvalidOptions(e.to_string())))
}

/// `WindowSize` in contract.ts: logical pixels, the page's area.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size {
    pub width: f64,
    pub height: f64,
}

/// `TabFocus` in contract.ts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TabFocus {
    All,
    #[default]
    System,
}

/// `FrameRate` in contract.ts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum FrameRate {
    #[serde(rename = "display")]
    Display,
    #[default]
    #[serde(rename = "60fps")]
    Sixty,
}

/// How the window opens: `size`, `minSize`, `title`, `tabFocus` and
/// `frameRate` from package.json. None = the native project's own.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Launch {
    pub size: Option<Size>,
    pub min_size: Option<Size>,
    pub title: Option<String>,
    pub tab_focus: TabFocus,
    pub frame_rate: FrameRate,
}

impl Launch {
    pub fn from_package_json(text: &str) -> Result<Self, InvalidOptions> {
        let keys = startup_keys(text)?;
        for (name, size) in [("size", keys.size), ("minSize", keys.min_size)] {
            let Some(size) = size else { continue };
            if !(size.width.is_finite() && size.height.is_finite() && size.width > 0.0 && size.height > 0.0) {
                return Err(in_package(InvalidOptions(format!(
                    "{name} must have a positive width and height in pixels, got {}×{}",
                    size.width, size.height
                ))));
            }
        }
        if let (Some(size), Some(min)) = (keys.size, keys.min_size) {
            if size.width < min.width || size.height < min.height {
                return Err(in_package(InvalidOptions(format!(
                    "size {}×{} is smaller than minSize {}×{}",
                    size.width, size.height, min.width, min.height
                ))));
            }
        }
        Ok(Self {
            size: keys.size,
            min_size: keys.min_size,
            title: keys.title,
            tab_focus: keys.tab_focus.unwrap_or_default(),
            frame_rate: keys.frame_rate.unwrap_or_default(),
        })
    }
}

/// When the window first appears: `showWhen` and `showTimeout` from package.json.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirstShow {
    pub when: ShowWhen,
    pub timeout: Duration,
}

impl Default for FirstShow {
    fn default() -> Self {
        Self { when: ShowWhen::Immediately, timeout: Duration::from_millis(3000) }
    }
}

impl FirstShow {
    pub fn from_package_json(text: &str) -> Result<Self, InvalidOptions> {
        let mut first_show = Self::default();
        let keys = startup_keys(text)?;
        if let Some(when) = keys.show_when {
            first_show.when = when;
        }
        if let Some(millis) = keys.show_timeout {
            if !millis.is_finite() || millis < 0.0 {
                return Err(in_package(InvalidOptions(format!(
                    "showTimeout must be a non-negative number of milliseconds, got {millis}"
                ))));
            }
            first_show.timeout = Duration::from_secs_f64(millis / 1000.0);
        }
        Ok(first_show)
    }

    /// The mode this platform actually does.
    pub fn effective_when(&self) -> ShowWhen {
        if self.when.supported() {
            self.when
        } else {
            ShowWhen::Immediately
        }
    }
}

fn in_package(e: InvalidOptions) -> InvalidOptions {
    InvalidOptions(format!("package.json \"chain.window\": {}", e.0))
}

/// package.json's `"chain": { "window": ... }`, if there is one.
fn package_window_options(text: &str) -> Result<Option<serde_json::Value>, InvalidOptions> {
    let package: serde_json::Value =
        serde_json::from_str(text).map_err(|e| in_package(InvalidOptions(e.to_string())))?;
    match package.get("chain").and_then(|chain| chain.get("window")) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(window) => Ok(Some(window.clone())),
    }
}

pub type Rgba = [u8; 4];

/// A window's chrome as asked for, defaults included.
#[derive(Debug, Clone, PartialEq)]
pub struct Chrome {
    pub style: TitleBarStyle,
    pub size: TitleBarSize,
    /// None = the style's default.
    pub title_visible: Option<bool>,
    pub close: bool,
    pub minimize: bool,
    pub zoom: bool,
    pub position: Option<ButtonsPosition>,
    pub appearance: Appearance,
    pub background_color: Option<Rgba>,
}

impl Default for Chrome {
    fn default() -> Self {
        Self {
            style: TitleBarStyle::Standard,
            size: TitleBarSize::Standard,
            title_visible: None,
            close: true,
            minimize: true,
            zoom: true,
            position: None,
            appearance: Appearance::System,
            background_color: None,
        }
    }
}

/// `#rgb`, `#rgba`, `#rrggbb` or `#rrggbbaa`.
pub fn parse_color(text: &str) -> Result<Rgba, InvalidOptions> {
    let invalid = || InvalidOptions(format!("backgroundColor must be #rgb, #rgba, #rrggbb or #rrggbbaa, got {text:?}"));
    let hex = text.strip_prefix('#').filter(|h| h.chars().all(|c| c.is_ascii_hexdigit())).ok_or_else(invalid)?;
    let digit = |i: usize| u8::from_str_radix(&hex[i..=i], 16).expect("checked hex digit");
    let pair = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).expect("checked hex digits");
    match hex.len() {
        3 | 4 => {
            let alpha = if hex.len() == 4 { digit(3) * 17 } else { 255 };
            Ok([digit(0) * 17, digit(1) * 17, digit(2) * 17, alpha])
        }
        6 | 8 => {
            let alpha = if hex.len() == 8 { pair(6) } else { 255 };
            Ok([pair(0), pair(2), pair(4), alpha])
        }
        _ => Err(invalid()),
    }
}

pub fn format_color([r, g, b, a]: Rgba) -> String {
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

fn check_position(position: &ButtonsPosition) -> Result<(), InvalidOptions> {
    for (name, value) in [("left", position.left), ("centerY", position.center_y)] {
        if !value.is_finite() || value < 0.0 {
            return Err(InvalidOptions(format!(
                "windowButtons.position.{name} must be a non-negative number of pixels, got {value}"
            )));
        }
    }
    Ok(())
}

impl Chrome {
    /// The `"chain": { "window": ... }` part of the app's package.json,
    /// over the defaults.
    pub fn from_package_json(text: &str) -> Result<Self, InvalidOptions> {
        let mut chrome = Self::default();
        if let Some(mut window) = package_window_options(text)? {
            if let Some(keys) = window.as_object_mut() {
                STARTUP_KEYS.iter().for_each(|key| _ = keys.remove(*key));
            }
            chrome.merge(window).map_err(in_package)?;
        }
        Ok(chrome)
    }

    /// Applies a `WindowOptions` JSON value — all of it, or none of it
    /// when anything in it is invalid.
    pub fn merge(&mut self, options: serde_json::Value) -> Result<(), InvalidOptions> {
        if let Some(key) = STARTUP_KEYS.iter().find(|key| options.get(**key).is_some()) {
            return Err(InvalidOptions(format!(
                "{key} only applies at startup — set it in package.json \"chain.window\""
            )));
        }
        let options: WindowOptions = serde_json::from_value(options).map_err(|e| InvalidOptions(e.to_string()))?;
        let background_color = match &options.background_color {
            Some(Some(text)) => Some(Some(parse_color(text)?)),
            Some(None) => Some(None),
            None => None,
        };
        let buttons = options.window_buttons.unwrap_or_default();
        if let Some(Some(position)) = &buttons.position {
            check_position(position)?;
        }

        let defaults = Self::default();
        if let Some(style) = options.title_bar_style {
            self.style = style.unwrap_or(defaults.style);
        }
        if let Some(size) = options.title_bar_size {
            self.size = size.unwrap_or(defaults.size);
        }
        if let Some(visible) = options.title_visible {
            self.title_visible = visible;
        }
        if let Some(close) = buttons.close {
            self.close = close.unwrap_or(defaults.close);
        }
        if let Some(minimize) = buttons.minimize {
            self.minimize = minimize.unwrap_or(defaults.minimize);
        }
        if let Some(zoom) = buttons.zoom {
            self.zoom = zoom.unwrap_or(defaults.zoom);
        }
        if let Some(position) = buttons.position {
            self.position = position;
        }
        if let Some(appearance) = options.appearance {
            self.appearance = appearance.unwrap_or(defaults.appearance);
        }
        if let Some(color) = background_color {
            self.background_color = color;
        }
        Ok(())
    }

    /// The style this platform actually shows.
    pub fn effective_style(&self) -> TitleBarStyle {
        if self.style.supported() {
            self.style
        } else {
            TitleBarStyle::Standard
        }
    }

    /// The size this platform actually shows: only macOS has the larger
    /// bars, and `hidden` has no bar.
    pub fn effective_size(&self) -> TitleBarSize {
        if cfg!(target_os = "macos") && self.effective_style() != TitleBarStyle::Hidden {
            self.size
        } else {
            TitleBarSize::Standard
        }
    }

    pub fn title_shown(&self) -> bool {
        if !cfg!(target_os = "macos") {
            return true;
        }
        match self.effective_style() {
            TitleBarStyle::Hidden => false,
            TitleBarStyle::Overlay => self.title_visible.unwrap_or(false),
            TitleBarStyle::Standard | TitleBarStyle::Transparent => self.title_visible.unwrap_or(true),
        }
    }

    pub fn resolved(&self) -> ResolvedOptions {
        let mac = cfg!(target_os = "macos");
        let shown = |button: bool| !mac || (button && self.effective_style() != TitleBarStyle::Hidden);
        ResolvedOptions {
            title_bar_style: self.effective_style(),
            title_bar_size: self.effective_size(),
            title_visible: self.title_shown(),
            window_buttons: ResolvedButtons {
                close: shown(self.close),
                minimize: shown(self.minimize),
                zoom: shown(self.zoom),
                position: self.position.filter(|_| mac),
            },
            appearance: self.appearance,
            background_color: self.background_color.map(format_color),
        }
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedOptions {
    pub title_bar_style: TitleBarStyle,
    pub title_bar_size: TitleBarSize,
    pub title_visible: bool,
    pub window_buttons: ResolvedButtons,
    pub appearance: Appearance,
    pub background_color: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedButtons {
    pub close: bool,
    pub minimize: bool,
    pub zoom: bool,
    pub position: Option<ButtonsPosition>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// `TitleBarInsets` in contract.ts. All zero where no chrome is drawn over the page.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Insets {
    pub height: f64,
    pub left: f64,
    pub right: f64,
    pub window_buttons: Option<Rect>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowWhenModes {
    immediately: bool,
    first_paint: bool,
    show_called: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleBarStyles {
    standard: bool,
    transparent: bool,
    overlay: bool,
    hidden: bool,
}

/// `WindowAvailability` in contract.ts, for a Chain window on this platform.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Availability {
    available: bool,
    title_bar_styles: TitleBarStyles,
    title_bar_size: bool,
    title_visible: bool,
    window_buttons_position: bool,
    window_buttons_visibility: bool,
    appearance: bool,
    background_color: bool,
    drag_regions: bool,
    start_drag: bool,
    title_bar_insets: bool,
    full_screen: bool,
    show_when: ShowWhenModes,
    display_frame_rate: bool,
}

pub fn availability() -> Availability {
    let mac = cfg!(target_os = "macos");
    Availability {
        available: true,
        title_bar_styles: TitleBarStyles {
            standard: true,
            transparent: TitleBarStyle::Transparent.supported(),
            overlay: TitleBarStyle::Overlay.supported(),
            hidden: true,
        },
        title_bar_size: mac,
        title_visible: mac,
        window_buttons_position: mac,
        window_buttons_visibility: mac,
        appearance: true,
        background_color: true,
        drag_regions: true,
        start_drag: true,
        title_bar_insets: mac,
        full_screen: true,
        show_when: ShowWhenModes {
            immediately: true,
            first_paint: ShowWhen::FirstPaint.supported(),
            show_called: ShowWhen::ShowCalled.supported(),
        },
        display_frame_rate: display_frame_rate_supported(),
    }
}

#[cfg(not(target_os = "macos"))]
fn display_frame_rate_supported() -> bool {
    false
}

#[cfg(target_os = "macos")]
use macos::display_frame_rate_supported;
#[cfg(target_os = "macos")]
pub use macos::{apply, insets, page_configuration, page_draws_background, set_drag_regions, set_tab_focuses_all, set_undrawn, title_bar_double_click};

#[cfg(target_os = "macos")]
mod macos {
    use super::{Chrome, FrameRate, Insets, Rect, TitleBarSize, TitleBarStyle};
    use objc2::rc::Retained;
    use objc2_app_kit::{NSButton, NSWindow, NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{msg_send, sel, ClassType, MainThreadMarker};
    use objc2_foundation::{ns_string, NSArray, NSNumber, NSPoint, NSRect, NSString};
    use objc2_web_kit::{WKPreferences, WKWebViewConfiguration};

    const BUTTONS: [NSWindowButton; 3] =
        [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];

    fn window(ns_window: *mut std::ffi::c_void) -> Option<Retained<NSWindow>> {
        // SAFETY: Tauri's Window::ns_window(), alive while the window is.
        unsafe { Retained::retain(ns_window.cast::<NSWindow>()) }
    }

    fn buttons(window: &NSWindow) -> Option<[Retained<NSButton>; 3]> {
        let [close, minimize, zoom] = BUTTONS.map(|b| window.standardWindowButton(b));
        Some([close?, minimize?, zoom?])
    }

    fn full_screen(window: &NSWindow) -> bool {
        window.styleMask().contains(NSWindowStyleMask::FullScreen)
    }

    /// The system title bar's height — `contentLayoutRect` leaves it out
    /// even when the page runs under it.
    fn bar_height(window: &NSWindow) -> f64 {
        let frame = window.frame();
        let content = window.contentLayoutRect();
        (frame.size.height - (content.origin.y + content.size.height)).max(0.0)
    }

    /// Sets the window's style, title and buttons to `chrome`. Main thread.
    pub fn apply(ns_window: *mut std::ffi::c_void, chrome: &Chrome) {
        let Some(window) = window(ns_window) else { return };
        let style = chrome.effective_style();
        let mut mask = window.styleMask();
        mask.set(NSWindowStyleMask::FullSizeContentView, style.page_under_bar());
        if mask != window.styleMask() {
            window.setStyleMask(mask);
        }
        window.setTitlebarAppearsTransparent(style != TitleBarStyle::Standard);
        window.setTitleVisibility(if chrome.title_shown() {
            NSWindowTitleVisibility::Visible
        } else {
            NSWindowTitleVisibility::Hidden
        });
        if let Some(buttons) = buttons(&window) {
            let hidden = style == TitleBarStyle::Hidden;
            for (button, shown) in buttons.iter().zip([chrome.close, chrome.minimize, chrome.zoom]) {
                button.setHidden(hidden || !shown);
            }
        }
        let size = match chrome.effective_size() {
            TitleBarSize::Standard => 0,
            TitleBarSize::Medium => 1,
            TitleBarSize::Large => 2,
        };
        let position = chrome.position.filter(|_| style != TitleBarStyle::Hidden);
        let (left, center_y) = position.map_or((0.0, 0.0), |p| (p.left, p.center_y));
        // SAFETY: as window() above; both run on the main thread.
        unsafe {
            chain_window_set_title_bar_size(ns_window, size);
            chain_window_place_buttons(ns_window, position.is_some(), left, center_y);
        }
    }

    /// The chrome over the page, in points from its top-left. Main thread.
    pub fn insets(ns_window: *mut std::ffi::c_void, chrome: &Chrome) -> Insets {
        let Some(window) = window(ns_window) else { return Insets::default() };
        let style = chrome.effective_style();
        if full_screen(&window) || !style.page_under_bar() {
            return Insets::default();
        }
        let window_height = window.frame().size.height;
        let visible: Vec<NSRect> = buttons(&window)
            .into_iter()
            .flatten()
            .filter(|button| !button.isHidden())
            .map(|button| button.convertRect_toView(button.bounds(), None))
            .collect();
        let window_buttons = visible.into_iter().reduce(|a, b| a.union(b)).map(|r| Rect {
            x: r.origin.x,
            y: window_height - (r.origin.y + r.size.height),
            width: r.size.width,
            height: r.size.height,
        });
        Insets {
            height: if style == TitleBarStyle::Overlay { bar_height(&window) } else { 0.0 },
            left: window_buttons.map_or(0.0, |r| r.x + r.width),
            right: 0.0,
            window_buttons,
        }
    }

    /// Keeps the window on screen, key and in its place, but undrawn and
    /// letting clicks through — so the app launches as usual and WebKit
    /// keeps rendering the page (it stops for an ordered-out window).
    /// Main thread.
    pub fn set_undrawn(ns_window: *mut std::ffi::c_void, undrawn: bool) {
        let Some(window) = window(ns_window) else { return };
        let alpha: f64 = if undrawn { 0.0 } else { 1.0 };
        // SAFETY: -[NSWindow setAlphaValue:] takes a CGFloat (f64 here);
        // objc2-app-kit only binds it behind a feature chain-core doesn't use.
        let _: () = unsafe { msg_send![&*window, setAlphaValue: alpha] };
        window.setIgnoresMouseEvents(undrawn);
    }

    /// Whether the page's WKWebView paints its own default background
    /// (white, or dark grey in dark mode) behind the page. Off while the
    /// app sets a window background colour, so that colour shows before
    /// the page paints. Tauri doesn't do this on macOS; there's no public
    /// API for it — it's the KVC key wry sets for transparent windows.
    /// Main thread, from `with_webview`.
    pub fn page_draws_background(webview: *mut std::ffi::c_void, draws: bool) {
        // SAFETY: Tauri's PlatformWebview::inner(), the WKWebView, valid
        // for the with_webview callback this runs in.
        let Some(webview) = (unsafe { Retained::retain(webview.cast::<AnyObject>()) }) else { return };
        let value = NSNumber::new_bool(draws);
        let _: () = unsafe { msg_send![&*webview, setValue: &*value, forKey: ns_string!("drawsBackground")] };
    }

    /// Whether Tab moves focus to every focusable element in the page, not
    /// just what macOS's Keyboard navigation setting allows. It's WebKit's
    /// `tabFocusesLinks`, which takes buttons and other controls along with
    /// links (WebCore's `EventHandler::tabsToAllFormControls`). Kept across
    /// reloads. Main thread, from `with_webview`.
    pub fn set_tab_focuses_all(webview: *mut std::ffi::c_void, all: bool) {
        // SAFETY: Tauri's PlatformWebview::inner(), the WKWebView, valid
        // for the with_webview callback this runs in. The configuration is
        // a copy, but its preferences are the webview's own.
        let Some(webview) = (unsafe { Retained::retain(webview.cast::<AnyObject>()) }) else { return };
        unsafe {
            let configuration: Retained<AnyObject> = msg_send![&*webview, configuration];
            let preferences: Retained<AnyObject> = msg_send![&*configuration, preferences];
            let _: () = msg_send![&*preferences, setTabFocusesLinks: all];
        }
    }

    /// WebKit's feature (Safari's Develop → Feature Flags: "Prefer Page
    /// Rendering Updates near 60fps") that holds pages to 60 fps on faster
    /// displays. Unpublished, so checked before use. It's read when the
    /// page is created: switching it on a live WKWebView changes nothing.
    const NEAR_60FPS: &str = "PreferPageRenderingUpdatesNear60FPSEnabled";

    fn preference_feature(key: &str) -> Option<Retained<AnyObject>> {
        let class: &AnyClass = WKPreferences::class();
        if !class.metaclass().responds_to(sel!(_features)) || !class.responds_to(sel!(_setEnabled:forFeature:)) {
            return None;
        }
        // SAFETY: both selectors checked above; `_features` is an NSArray of _WKFeature.
        let features: Retained<NSArray<AnyObject>> = unsafe { msg_send![class, _features] };
        features.iter().find(|feature| {
            let name: Option<Retained<NSString>> = unsafe { msg_send![&**feature, key] };
            name.is_some_and(|name| name.to_string() == key)
        })
    }

    pub fn display_frame_rate_supported() -> bool {
        preference_feature(NEAR_60FPS).is_some()
    }

    /// A configuration for the app page's WKWebView, made before the page
    /// is: `frameRate` only takes effect there. None off the main thread.
    pub fn page_configuration(frame_rate: FrameRate) -> Option<Retained<WKWebViewConfiguration>> {
        let configuration = unsafe { WKWebViewConfiguration::new(MainThreadMarker::new()?) };
        if let Some(feature) = preference_feature(NEAR_60FPS) {
            let preferences = unsafe { configuration.preferences() };
            let _: () = unsafe { msg_send![&*preferences, _setEnabled: frame_rate == FrameRate::Sixty, forFeature: &*feature] };
        }
        Some(configuration)
    }

    extern "C" {
        fn chain_window_set_drag_regions(
            webview: *mut std::ffi::c_void,
            regions: *const f64,
            region_count: usize,
            holes: *const f64,
            hole_count: usize,
        );
        fn chain_window_title_bar_double_click(ns_window: *mut std::ffi::c_void);
        fn chain_window_set_title_bar_size(ns_window: *mut std::ffi::c_void, size: isize);
        fn chain_window_place_buttons(ns_window: *mut std::ffi::c_void, keep: bool, left: f64, center_y: f64);
    }

    fn flat(rects: &[Rect]) -> Vec<f64> {
        rects.iter().flat_map(|r| [r.x, r.y, r.width, r.height]).collect()
    }

    /// Where a press on the page drags the window: inside `regions`, outside
    /// `holes`, in CSS pixels from the page's top-left. A view over the
    /// page takes those presses (swift/ChainWindow.swift); the rest still
    /// reach the page. Main thread, from `with_webview`.
    pub fn set_drag_regions(webview: *mut std::ffi::c_void, regions: &[Rect], holes: &[Rect]) {
        if webview.is_null() {
            return;
        }
        let (regions, holes) = (flat(regions), flat(holes));
        // SAFETY: Tauri's PlatformWebview::inner(), the WKWebView, valid for
        // the with_webview callback this runs in; each slice is 4 f64s per rect.
        unsafe { chain_window_set_drag_regions(webview, regions.as_ptr(), regions.len() / 4, holes.as_ptr(), holes.len() / 4) };
    }

    /// What double-clicking the title bar does, per System Settings. Main thread.
    pub fn title_bar_double_click(ns_window: *mut std::ffi::c_void) {
        if !ns_window.is_null() {
            // SAFETY: Tauri's Window::ns_window(), alive while the window is.
            unsafe { chain_window_title_bar_double_click(ns_window) };
        }
    }

    trait Union {
        fn union(self, other: Self) -> Self;
    }

    impl Union for NSRect {
        fn union(self, other: Self) -> Self {
            let left = self.origin.x.min(other.origin.x);
            let bottom = self.origin.y.min(other.origin.y);
            let right = (self.origin.x + self.size.width).max(other.origin.x + other.size.width);
            let top = (self.origin.y + self.size.height).max(other.origin.y + other.size.height);
            NSRect::new(NSPoint::new(left, bottom), objc2_foundation::NSSize::new(right - left, top - bottom))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn no_window_options_is_todays_window() {
        let chrome = Chrome::from_package_json(r#"{ "name": "app", "chain": { "gpl": false } }"#).unwrap();
        assert_eq!(chrome, Chrome::default());
        assert_eq!(Chrome::from_package_json(r#"{ "name": "app" }"#).unwrap(), Chrome::default());
    }

    #[test]
    fn reads_options_from_package_json() {
        let chrome = Chrome::from_package_json(
            r##"{ "chain": { "window": {
                "titleBarStyle": "overlay",
                "windowButtons": { "zoom": false, "position": { "left": 16, "centerY": 22 } },
                "appearance": "dark",
                "backgroundColor": "#101418"
            } } }"##,
        )
        .unwrap();
        assert_eq!(chrome.style, TitleBarStyle::Overlay);
        assert!(!chrome.zoom && chrome.close);
        assert_eq!(chrome.position, Some(ButtonsPosition { left: 16.0, center_y: 22.0 }));
        assert_eq!(chrome.appearance, Appearance::Dark);
        assert_eq!(chrome.background_color, Some([0x10, 0x14, 0x18, 0xff]));
    }

    #[test]
    fn invalid_package_json_options_name_the_key() {
        let error = Chrome::from_package_json(r#"{ "chain": { "window": { "titleBarStyle": "glass" } } }"#).unwrap_err();
        assert!(error.0.starts_with("package.json \"chain.window\": ") && error.0.contains("glass"), "{}", error.0);
        let error = Chrome::from_package_json(r#"{ "chain": { "window": { "titlebar": "overlay" } } }"#).unwrap_err();
        assert!(error.0.contains("titlebar"), "{}", error.0);
    }

    #[test]
    fn merging_changes_only_what_is_given_and_null_resets() {
        let mut chrome = Chrome::default();
        chrome
            .merge(json!({ "titleBarStyle": "overlay", "titleVisible": true, "backgroundColor": "#fff",
                           "windowButtons": { "minimize": false, "position": { "left": 12, "centerY": 20 } } }))
            .unwrap();
        chrome.merge(json!({ "windowButtons": { "zoom": false } })).unwrap();
        assert!(!chrome.minimize && !chrome.zoom && chrome.position.is_some());
        chrome.merge(json!({ "titleVisible": null, "backgroundColor": null, "windowButtons": { "position": null } })).unwrap();
        assert_eq!(chrome.title_visible, None);
        assert_eq!(chrome.background_color, None);
        assert_eq!(chrome.position, None);
        assert_eq!(chrome.style, TitleBarStyle::Overlay);
        chrome.merge(json!({ "titleBarStyle": null, "windowButtons": { "minimize": null, "zoom": null } })).unwrap();
        assert_eq!(chrome, Chrome::default());
    }

    #[test]
    fn an_invalid_merge_changes_nothing() {
        let mut chrome = Chrome::default();
        let bad = [
            json!({ "titleBarStyle": "overlay", "backgroundColor": "red" }),
            json!({ "titleBarStyle": "overlay", "windowButtons": { "position": { "left": -1, "centerY": 0 } } }),
            json!({ "titleBarStyle": "overlay", "windowButtons": { "position": { "left": 1 } } }),
            json!({ "titleBarStyle": "glass" }),
            json!({ "extra": true }),
        ];
        for options in bad {
            assert!(chrome.merge(options.clone()).is_err(), "{options}");
            assert_eq!(chrome, Chrome::default(), "{options}");
        }
    }

    #[test]
    fn first_show_reads_its_keys_and_leaves_the_chrome_alone() {
        let package = r#"{ "chain": { "window": { "titleBarStyle": "overlay", "showWhen": "firstPaint", "showTimeout": 1500 } } }"#;
        let first_show = FirstShow::from_package_json(package).unwrap();
        assert_eq!(first_show, FirstShow { when: ShowWhen::FirstPaint, timeout: Duration::from_millis(1500) });
        assert_eq!(Chrome::from_package_json(package).unwrap().style, TitleBarStyle::Overlay);
        assert_eq!(FirstShow::from_package_json(r#"{ "name": "app" }"#).unwrap(), FirstShow::default());
        let nulls = r#"{ "chain": { "window": { "showWhen": null, "showTimeout": null } } }"#;
        assert_eq!(FirstShow::from_package_json(nulls).unwrap(), FirstShow::default());
        assert_eq!(FirstShow::default().timeout, Duration::from_secs(3));
    }

    #[test]
    fn invalid_first_show_options_name_the_key() {
        for (package, key) in [
            (r#"{ "chain": { "window": { "showWhen": "later" } } }"#, "later"),
            (r#"{ "chain": { "window": { "showTimeout": -1 } } }"#, "showTimeout"),
            (r#"{ "chain": { "window": { "showTimeout": "3s" } } }"#, "3s"),
        ] {
            let error = FirstShow::from_package_json(package).unwrap_err();
            assert!(error.0.starts_with("package.json \"chain.window\": ") && error.0.contains(key), "{}", error.0);
        }
    }

    #[test]
    fn set_options_refuses_startup_keys() {
        let mut chrome = Chrome::default();
        let error = chrome.merge(json!({ "titleBarStyle": "overlay", "showWhen": "firstPaint" })).unwrap_err();
        assert!(error.0.contains("showWhen") && error.0.contains("package.json"), "{}", error.0);
        assert!(chrome.merge(json!({ "showTimeout": 10 })).is_err());
        assert_eq!(chrome, Chrome::default());
    }

    #[test]
    fn launch_reads_its_keys_and_leaves_the_rest_alone() {
        let package = r#"{ "chain": { "window": { "titleBarStyle": "overlay", "showWhen": "firstPaint",
            "size": { "width": 1440, "height": 920 }, "minSize": { "width": 1180, "height": 760 },
            "title": "Lazify", "tabFocus": "all", "frameRate": "display" } } }"#;
        let launch = Launch::from_package_json(package).unwrap();
        assert_eq!(launch.size, Some(Size { width: 1440.0, height: 920.0 }));
        assert_eq!(launch.min_size, Some(Size { width: 1180.0, height: 760.0 }));
        assert_eq!(launch.title.as_deref(), Some("Lazify"));
        assert_eq!(launch.tab_focus, TabFocus::All);
        assert_eq!(launch.frame_rate, FrameRate::Display);
        assert_eq!(Chrome::from_package_json(package).unwrap().style, TitleBarStyle::Overlay);
        assert_eq!(FirstShow::from_package_json(package).unwrap().when, ShowWhen::FirstPaint);
        assert_eq!(Launch::from_package_json(r#"{ "name": "app" }"#).unwrap(), Launch::default());
        let nulls = r#"{ "chain": { "window": { "size": null, "minSize": null, "title": null, "tabFocus": null, "frameRate": null } } }"#;
        assert_eq!(Launch::from_package_json(nulls).unwrap(), Launch::default());
        assert_eq!(Launch::default().frame_rate, FrameRate::Sixty);
    }

    #[test]
    fn invalid_launch_options_name_the_key() {
        for (package, key) in [
            (r#"{ "chain": { "window": { "size": { "width": 0, "height": 600 } } } }"#, "size"),
            (r#"{ "chain": { "window": { "minSize": { "width": 800, "height": -1 } } } }"#, "minSize"),
            (r#"{ "chain": { "window": { "size": { "width": 800 } } } }"#, "height"),
            (r#"{ "chain": { "window": { "size": { "width": 800, "height": 600, "x": 0 } } } }"#, "x"),
            (r#"{ "chain": { "window": { "size": { "width": 800, "height": 600 }, "minSize": { "width": 900, "height": 600 } } } }"#, "minSize"),
            (r#"{ "chain": { "window": { "tabFocus": "links" } } }"#, "links"),
            (r#"{ "chain": { "window": { "frameRate": 120 } } }"#, "120"),
            (r#"{ "chain": { "window": { "title": 3 } } }"#, "3"),
        ] {
            let error = Launch::from_package_json(package).unwrap_err();
            assert!(error.0.starts_with("package.json \"chain.window\": ") && error.0.contains(key), "{}", error.0);
        }
    }

    #[test]
    fn set_options_refuses_launch_keys() {
        let mut chrome = Chrome::default();
        for key in ["size", "minSize", "title", "tabFocus", "frameRate"] {
            let error = chrome.merge(json!({ key: null })).unwrap_err();
            assert!(error.0.contains(key) && error.0.contains("package.json"), "{}", error.0);
        }
    }

    #[test]
    fn first_show_falls_back_where_unsupported() {
        let first_paint = FirstShow { when: ShowWhen::FirstPaint, ..FirstShow::default() };
        let expected = if cfg!(target_os = "macos") { ShowWhen::FirstPaint } else { ShowWhen::Immediately };
        assert_eq!(first_paint.effective_when(), expected);
    }

    #[test]
    fn parses_css_hex_colors() {
        assert_eq!(parse_color("#abc").unwrap(), [0xaa, 0xbb, 0xcc, 0xff]);
        assert_eq!(parse_color("#abc8").unwrap(), [0xaa, 0xbb, 0xcc, 0x88]);
        assert_eq!(parse_color("#A1B2C3").unwrap(), [0xa1, 0xb2, 0xc3, 0xff]);
        assert_eq!(parse_color("#a1b2c380").unwrap(), [0xa1, 0xb2, 0xc3, 0x80]);
        for bad in ["abc", "#ab", "#abcde", "#ggg", "#", "#a1b2c3d4e5"] {
            assert!(parse_color(bad).is_err(), "{bad}");
        }
        assert_eq!(format_color([0x0a, 0xff, 0, 0x80]), "#0aff0080");
    }

    #[test]
    fn title_text_defaults_follow_the_style() {
        let mut chrome = Chrome::default();
        assert!(chrome.title_shown());
        chrome.style = TitleBarStyle::Overlay;
        assert_eq!(chrome.title_shown(), !cfg!(target_os = "macos"));
        chrome.title_visible = Some(true);
        assert!(chrome.title_shown());
        chrome.style = TitleBarStyle::Hidden;
        assert_eq!(chrome.title_shown(), !cfg!(target_os = "macos"));
    }

    #[test]
    fn resolved_options_show_what_this_platform_does() {
        let mut chrome = Chrome::default();
        chrome.merge(json!({ "titleBarStyle": "overlay", "windowButtons": { "zoom": false } })).unwrap();
        let resolved = chrome.resolved();
        if cfg!(target_os = "macos") {
            assert_eq!(resolved.title_bar_style, TitleBarStyle::Overlay);
            assert!(!resolved.window_buttons.zoom && !resolved.title_visible);
        } else {
            assert_eq!(resolved.title_bar_style, TitleBarStyle::Standard);
            assert!(resolved.window_buttons.zoom && resolved.title_visible);
        }
        chrome.style = TitleBarStyle::Hidden;
        assert_eq!(chrome.resolved().title_bar_style, TitleBarStyle::Hidden);
    }
}
