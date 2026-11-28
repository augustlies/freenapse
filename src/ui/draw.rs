//! Small GDI helpers: colours, fonts, rounded shapes, gradients, translucent
//! layers (AlphaBlend), icon glyphs from the Segoe icon font, and text.

#![allow(dead_code, non_snake_case, unsafe_op_in_unsafe_fn)]

use std::ffi::c_void;
use std::mem;
use std::ptr;

use windows_sys::Win32::Foundation::{POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Blend `t` of colour `a` over `b` (t = 1 gives `a`).
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |shift: u32| {
        let x = ((a >> shift) & 0xff) as f32;
        let y = ((b >> shift) & 0xff) as f32;
        (y + (x - y) * t).round().clamp(0.0, 255.0) as u32
    };
    ch(0) | (ch(8) << 8) | (ch(16) << 16)
}

/// Matte industrial dark palette for a native hardware control utility.
/// Verified against tools/contrast.py (WCAG AA >= 4.5:1 text, >= 3:1 tracks).
pub mod theme {
    use super::rgb;
    pub const BG: u32 = rgb(0x11, 0x12, 0x15);
    pub const PANEL: u32 = rgb(0x15, 0x17, 0x1b);
    pub const CARD: u32 = rgb(0x1b, 0x1e, 0x24);
    pub const CARD_HI: u32 = rgb(0x23, 0x27, 0x30);
    pub const FIELD: u32 = rgb(0x13, 0x15, 0x19);
    pub const FIELD_HI: u32 = rgb(0x21, 0x25, 0x2e);
    pub const LINE: u32 = rgb(0x2a, 0x2f, 0x3a);
    pub const TRACK: u32 = rgb(0x6c, 0x75, 0x86);
    pub const DIVIDER: u32 = rgb(0x23, 0x27, 0x30);
    pub const TEXT: u32 = rgb(0xf3, 0xf5, 0xf8);
    pub const MUTED: u32 = rgb(0xa1, 0xaa, 0xba);
    pub const DIM: u32 = rgb(0x8e, 0x97, 0xa8);
    pub const ACCENT: u32 = rgb(0x22, 0xc5, 0x5e);
    pub const ACCENT_DK: u32 = rgb(0x19, 0xa3, 0x4c);
    pub const ACCENT_HI: u32 = rgb(0x34, 0xd4, 0x6e);
    pub const ON_ACCENT: u32 = rgb(0x08, 0x14, 0x0c);
    pub const ACCENT_TEXT: u32 = rgb(0x4a, 0xde, 0x80);
    pub const WARN: u32 = rgb(0xf5, 0x9e, 0x0b);
    pub const ERR: u32 = rgb(0xf8, 0x71, 0x71);
    pub const BLUE: u32 = rgb(0x38, 0xbd, 0xf8);
    pub const WHITE: u32 = rgb(0xff, 0xff, 0xff);
    pub const BLACK: u32 = rgb(0, 0, 0);
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

pub fn inset(r: &RECT, dx: i32, dy: i32) -> RECT {
    RECT { left: r.left + dx, top: r.top + dy, right: r.right - dx, bottom: r.bottom - dy }
}

pub fn offset(r: &RECT, dx: i32, dy: i32) -> RECT {
    RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }
}

pub fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

pub const DT_LEFT_: u32 = 0;
pub const DT_CENTER_: u32 = 1;
pub const DT_VCENTER_: u32 = 4;
pub const DT_WORDBREAK_: u32 = 16;
pub const DT_SINGLELINE_: u32 = 32;
pub const DT_NOPREFIX_: u32 = 2048;
pub const DT_END_ELLIPSIS_: u32 = 32768;
/// Single line, vertically centred, left aligned.
pub const DT_ROW: u32 = DT_LEFT_ | DT_VCENTER_ | DT_SINGLELINE_ | DT_NOPREFIX_ | DT_END_ELLIPSIS_;
/// Single line, centred both ways.
pub const DT_MID: u32 = DT_CENTER_ | DT_VCENTER_ | DT_SINGLELINE_ | DT_NOPREFIX_;

/// The Windows 11 type ramp (DESIGN.md section 3.2) in Segoe UI Variable,
/// falling back to Segoe UI where the variable faces are missing.
pub struct Fonts {
    /// Body 14 regular.
    pub body: HFONT,
    /// Body strong 14 semibold: row titles, card titles, nav labels, buttons.
    pub bold: HFONT,
    /// Caption 12 regular.
    pub small: HFONT,
    /// Caption 12 semibold: badges and the tile source.
    pub caps: HFONT,
    /// Subtitle 20 semibold.
    pub h2: HFONT,
    /// Title 22 semibold sans-serif: the page title.
    pub title: HFONT,
    /// Display 38 bold monospace: the battery percentage telemetry readout.
    pub big: HFONT,
    /// Monospace 13 semibold: numeric telemetry (DPI, Hz, curve coords, battery label).
    pub mono: HFONT,
    /// Body large 18 semibold: the wordmark.
    pub logo: HFONT,
    /// Segoe Fluent Icons (Segoe MDL2 Assets on Windows 10) at three sizes.
    pub icon: HFONT,
    pub icon_lg: HFONT,
    pub icon_sm: HFONT,
}

impl Fonts {
    pub unsafe fn new(scale: f32) -> Fonts {
        let px = |v: f32| (v * scale).round() as i32;
        Fonts {
            body: ui_font(Face::Text, px(14.0), false),
            bold: ui_font(Face::Text, px(14.0), true),
            small: ui_font(Face::Small, px(12.0), false),
            caps: ui_font(Face::Small, px(12.0), true),
            h2: ui_font(Face::Display, px(18.0), true),
            title: ui_font(Face::Display, px(22.0), true),
            big: mono_font(px(38.0), true),
            mono: mono_font(px(13.0), true),
            logo: ui_font(Face::Display, px(17.0), true),
            icon: icon_font(px(16.0)),
            icon_lg: icon_font(px(20.0)),
            icon_sm: icon_font(px(12.0)),
        }
    }

    pub unsafe fn free(&self) {
        for f in [self.body, self.bold, self.small, self.caps, self.h2, self.title, self.big, self.mono, self.logo, self.icon, self.icon_lg, self.icon_sm] {
            DeleteObject(f);
        }
    }
}

unsafe fn font(face: &str, px: i32, weight: u32) -> HFONT {
    CreateFontW(
        -px,
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        ANTIALIASED_QUALITY as u32,
        (DEFAULT_PITCH | FF_DONTCARE) as u32,
        wide(face).as_ptr(),
    )
}

/// The three optical sizes of Segoe UI Variable.
#[derive(Clone, Copy)]
enum Face {
    Small,
    Text,
    Display,
}

/// A font of the type ramp: the first of `faces` that is installed (GDI
/// silently substitutes a missing face, so the face name is read back).
unsafe fn first_font(faces: &[&str], px: i32, weight: u32) -> HFONT {
    for face in faces {
        let f = font(face, px, weight);
        let dc = GetDC(0);
        let old = SelectObject(dc, f);
        let mut name = [0u16; 64];
        let n = GetTextFaceW(dc, name.len() as i32, name.as_mut_ptr());
        SelectObject(dc, old);
        ReleaseDC(0, dc);
        let got = String::from_utf16_lossy(&name[..n.max(1) as usize - 1]);
        if got.eq_ignore_ascii_case(face) {
            return f;
        }
        DeleteObject(f);
    }
    font(faces[faces.len() - 1], px, weight)
}

/// Segoe UI Variable at the given optical size; the semibold cut is its own
/// GDI family, so it is asked for by name (Windows 10: Segoe UI Semibold).
unsafe fn ui_font(face: Face, px: i32, semibold: bool) -> HFONT {
    if cfg!(feature = "zh-cn") {
        return first_font(&["Microsoft YaHei UI", "Noto Sans CJK SC", "Microsoft YaHei", "SimSun"], px, if semibold { FW_SEMIBOLD } else { FW_NORMAL });
    }
    let faces: &[&str] = match (face, semibold) {
        (Face::Small, false) => &["Segoe UI Variable Small", "Segoe UI"],
        (Face::Small, true) => &["Segoe UI Variable Small Semibol", "Segoe UI Semibold", "Segoe UI"],
        (Face::Text, false) => &["Segoe UI Variable Text", "Segoe UI"],
        (Face::Text, true) => &["Segoe UI Variable Text Semibold", "Segoe UI Semibold", "Segoe UI"],
        (Face::Display, false) => &["Segoe UI Variable Display", "Segoe UI"],
        (Face::Display, true) => &["Segoe UI Variable Display Semib", "Segoe UI Semibold", "Segoe UI"],
    };
    first_font(faces, px, if semibold { FW_SEMIBOLD } else { FW_NORMAL })
}

/// Monospace telemetry font for numeric readouts (DPI, Hz, battery, curve coordinates).
unsafe fn mono_font(px: i32, bold: bool) -> HFONT {
    first_font(&["Cascadia Mono", "Consolas", "Courier New"], px, if bold { FW_BOLD } else { FW_NORMAL })
}

/// The system icon font: Fluent on Windows 11, MDL2 on Windows 10 (same code points).
unsafe fn icon_font(px: i32) -> HFONT {
    first_font(&["Segoe Fluent Icons", "Segoe MDL2 Assets", "Segoe UI Symbol"], px, FW_NORMAL)
}

/// Glyphs of the Segoe icon font used in the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Mouse,
    Speed,
    Track,
    Battery,
    Flag,
    Gear,
    Search,
    Folder,
    Refresh,
    Trash,
    Add,
    Edit,
    Check,
    Info,
    Wifi,
    Keyboard,
    Record,
    Stop,
    Bolt,
    Warning,
    Layers,
    Program,
    Power,
    Sync,
    Document,
    Sliders,
    Checklist,
    Link,
    Play,
    Help,
    Cable,
    ChevronRight,
    ChevronDown,
    Filter,
    Close,
}

impl Icon {
    pub fn glyph(self) -> u16 {
        match self {
            Icon::Mouse => 0xE962,
            Icon::Speed => 0xEC4A,
            Icon::Track => 0xE9A6,
            Icon::Battery => 0xE83F,
            Icon::Flag => 0xE7C1,
            Icon::Gear => 0xE713,
            Icon::Search => 0xE721,
            Icon::Folder => 0xE8B7,
            Icon::Refresh => 0xE72C,
            Icon::Trash => 0xE74D,
            Icon::Add => 0xE710,
            Icon::Edit => 0xE70F,
            Icon::Check => 0xE73E,
            Icon::Info => 0xE946,
            Icon::Wifi => 0xE701,
            Icon::Keyboard => 0xE765,
            Icon::Record => 0xE7C8,
            Icon::Stop => 0xE71A,
            Icon::Bolt => 0xE945,
            Icon::Warning => 0xE7BA,
            Icon::Layers => 0xE81E,
            Icon::Program => 0xE8FC,
            Icon::Power => 0xE7E8,
            Icon::Sync => 0xE895,
            Icon::Document => 0xE8A5,
            Icon::Sliders => 0xE9E9,
            Icon::Checklist => 0xE9D5,
            Icon::Link => 0xE71B,
            Icon::Play => 0xE768,
            Icon::Help => 0xE9CE,
            Icon::Cable => 0xE839,
            Icon::ChevronRight => 0xE76C,
            Icon::ChevronDown => 0xE70D,
            Icon::Filter => 0xE71C,
            Icon::Close => 0xE711,
        }
    }
}

/// Draw an icon glyph centred on (cx, cy).
pub unsafe fn icon(dc: HDC, font: HFONT, cx: i32, cy: i32, ic: Icon, color: u32) {
    let glyph = [ic.glyph()];
    let mut indices = [0u16];
    let old = SelectObject(dc, font);
    let mut metrics: TEXTMETRICW = mem::zeroed();
    GetTextMetricsW(dc, &mut metrics);
    GetGlyphIndicesW(dc, glyph.as_ptr(), 1, indices.as_mut_ptr(), GGI_MARK_NONEXISTING_GLYPHS);
    SelectObject(dc, old);
    if indices[0] == 0xffff {
        line_icon(dc, cx, cy, metrics.tmHeight.max(12), ic, if color == theme::ACCENT { theme::ACCENT_TEXT } else { color });
        return;
    }
    let s = String::from_utf16_lossy(&glyph);
    text(dc, &rect(cx - 40, cy - 40, 80, 80), &s, font, color, DT_MID);
}

pub unsafe fn fill(dc: HDC, r: &RECT, color: u32) {
    let b = CreateSolidBrush(color);
    FillRect(dc, r, b);
    DeleteObject(b);
}

unsafe fn with_brush_pen(dc: HDC, fill: Option<u32>, border: Option<(u32, i32)>, f: impl FnOnce()) {
    let brush = match fill {
        Some(c) => CreateSolidBrush(c),
        None => GetStockObject(NULL_BRUSH),
    };
    let pen = match border {
        Some((c, w)) => CreatePen(PS_SOLID, w, c),
        None => GetStockObject(NULL_PEN),
    };
    let ob = SelectObject(dc, brush);
    let op = SelectObject(dc, pen);
    f();
    SelectObject(dc, ob);
    SelectObject(dc, op);
    if fill.is_some() {
        DeleteObject(brush);
    }
    if border.is_some() {
        DeleteObject(pen);
    }
}

pub unsafe fn round(dc: HDC, r: &RECT, radius: i32, fill: Option<u32>, border: Option<(u32, i32)>) {
    if gdip_round(dc, r, radius, fill, border) {
        return;
    }
    with_brush_pen(dc, fill, border, || {
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
    });
}

pub unsafe fn ellipse(dc: HDC, r: &RECT, fill: Option<u32>, border: Option<(u32, i32)>) {
    if gdip_ellipse(dc, r, fill, border) {
        return;
    }
    with_brush_pen(dc, fill, border, || {
        Ellipse(dc, r.left, r.top, r.right, r.bottom);
    });
}

pub unsafe fn circle(dc: HDC, cx: i32, cy: i32, radius: i32, fill: Option<u32>, border: Option<(u32, i32)>) {
    ellipse(dc, &rect(cx - radius, cy - radius, radius * 2, radius * 2), fill, border);
}

/// The freenapse mark (assets/logo.svg) on a 64-unit grid scaled to `size`:
/// an open ring, centre (32, 32) radius 17 with its gap at the top right, and
/// a dot leaving through the gap. Draws only the glyph; the caller paints the tile.
pub unsafe fn logo_mark(dc: HDC, x: i32, y: i32, size: i32, ring: u32, dot: u32) {
    if gdip_logo_mark(dc, x, y, size, ring, dot) {
        return;
    }
    let s = |v: f32| (v * size as f32 / 64.0).round() as i32;
    let pen = CreatePen(PS_SOLID, s(5.0).max(2), ring);
    let op = SelectObject(dc, pen);
    Arc(dc, x + s(15.0), y + s(15.0), x + s(49.0), y + s(49.0), x + s(41.26), y + s(17.74), x + s(46.26), y + s(22.74));
    SelectObject(dc, op);
    DeleteObject(pen);
    circle(dc, x + s(50.0), y + s(14.0), s(4.5).max(2), Some(dot), None);
}

pub unsafe fn polyline(dc: HDC, pts: &[POINT], color: u32, width: i32) {
    if gdip_polyline(dc, pts, color, width) {
        return;
    }
    let pen = CreatePen(PS_SOLID, width, color);
    let op = SelectObject(dc, pen);
    Polyline(dc, pts.as_ptr(), pts.len() as i32);
    SelectObject(dc, op);
    DeleteObject(pen);
}

pub unsafe fn polygon(dc: HDC, pts: &[POINT], fill: Option<u32>, border: Option<(u32, i32)>) {
    with_brush_pen(dc, fill, border, || {
        Polygon(dc, pts.as_ptr(), pts.len() as i32);
    });
}

pub unsafe fn text(dc: HDC, r: &RECT, s: &str, font: HFONT, color: u32, flags: u32) {
    text_raw(dc, r, &crate::i18n::text(s), font, color, flags);
}

/// For user content and machine values: no catalog lookup.
pub unsafe fn text_raw(dc: HDC, r: &RECT, s: &str, font: HFONT, color: u32, flags: u32) {
    let color = if [theme::ACCENT, theme::ACCENT_HI, theme::ACCENT_DK].contains(&color) { theme::ACCENT_TEXT } else { color };
    if gdip_text(dc, r, s, font, color, flags) {
        return;
    }
    let w = wide(s);
    let of = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, color);
    let mut rr = *r;
    DrawTextW(dc, w.as_ptr(), -1, &mut rr, flags);
    SelectObject(dc, of);
}

unsafe fn gdip_ready() -> bool {
    static STARTUP: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let token = *STARTUP.get_or_init(|| {
        let input = GdiplusStartupInput { GdiplusVersion: 1, DebugEventCallback: 0, SuppressBackgroundThread: 0, SuppressExternalCodecs: 0 };
        let mut token = 0;
        if unsafe { GdiplusStartup(&mut token, &input, ptr::null_mut()) } == Ok { token } else { 0 }
    });
    token != 0
}

unsafe fn gdip_round(dc: HDC, r: &RECT, radius: i32, fill: Option<u32>, border: Option<(u32, i32)>) -> bool {
    let w = (r.right - r.left) as f32;
    let h = (r.bottom - r.top) as f32;
    if !gdip_ready() || w <= 0.0 || h <= 0.0 {
        return false;
    }
    let mut graphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut graphics) != Ok || graphics.is_null() {
        return false;
    }
    GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    let mut path = ptr::null_mut();
    let mut ok = false;
    if GdipCreatePath(FillModeAlternate, &mut path) == Ok && !path.is_null() {
        let inset = if border.is_some() { 0.5 } else { 0.0 };
        let x = r.left as f32 + inset;
        let y = r.top as f32 + inset;
        let pw = (w - inset * 2.0).max(1.0);
        let ph = (h - inset * 2.0).max(1.0);
        let rad = (radius.max(0) as f32).min(pw * 0.5).min(ph * 0.5);
        let d = (rad * 2.0).max(1.0);
        if rad <= 0.5 {
            GdipAddPathRectangle(path, x, y, pw, ph);
        } else {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + pw - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + pw - d, y + ph - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + ph - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        ok = true;
        if let Some(c) = fill {
            let mut brush = ptr::null_mut();
            if GdipCreateSolidFill(gdip_color(c), &mut brush) == Ok && !brush.is_null() {
                GdipFillPath(graphics, brush as *mut GpBrush, path);
                GdipDeleteBrush(brush as *mut GpBrush);
            } else {
                ok = false;
            }
        }
        if let Some((c, bw)) = border {
            let mut pen = ptr::null_mut();
            if GdipCreatePen1(gdip_color(c), bw.max(1) as f32, UnitPixel, &mut pen) == Ok && !pen.is_null() {
                GdipDrawPath(graphics, pen, path);
                GdipDeletePen(pen);
            } else {
                ok = false;
            }
        }
        GdipDeletePath(path);
    }
    GdipDeleteGraphics(graphics);
    ok
}

unsafe fn gdip_ellipse(dc: HDC, r: &RECT, fill: Option<u32>, border: Option<(u32, i32)>) -> bool {
    let w = (r.right - r.left) as f32;
    let h = (r.bottom - r.top) as f32;
    if !gdip_ready() || w <= 0.0 || h <= 0.0 {
        return false;
    }
    let mut graphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut graphics) != Ok || graphics.is_null() {
        return false;
    }
    GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    let inset = if border.is_some() { 0.5 } else { 0.0 };
    let x = r.left as f32 + inset;
    let y = r.top as f32 + inset;
    let pw = (w - inset * 2.0).max(1.0);
    let ph = (h - inset * 2.0).max(1.0);
    let mut ok = true;
    if let Some(c) = fill {
        let mut brush = ptr::null_mut();
        if GdipCreateSolidFill(gdip_color(c), &mut brush) == Ok && !brush.is_null() {
            GdipFillEllipse(graphics, brush as *mut GpBrush, x, y, pw, ph);
            GdipDeleteBrush(brush as *mut GpBrush);
        } else {
            ok = false;
        }
    }
    if let Some((c, bw)) = border {
        let mut pen = ptr::null_mut();
        if GdipCreatePen1(gdip_color(c), bw.max(1) as f32, UnitPixel, &mut pen) == Ok && !pen.is_null() {
            GdipDrawEllipse(graphics, pen, x, y, pw, ph);
            GdipDeletePen(pen);
        } else {
            ok = false;
        }
    }
    GdipDeleteGraphics(graphics);
    ok
}

unsafe fn gdip_polyline(dc: HDC, pts: &[POINT], color: u32, width: i32) -> bool {
    if !gdip_ready() || pts.len() < 2 {
        return false;
    }
    let mut graphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut graphics) != Ok || graphics.is_null() {
        return false;
    }
    GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    let mut pen = ptr::null_mut();
    let mut ok = false;
    if GdipCreatePen1(gdip_color(color), width.max(1) as f32, UnitPixel, &mut pen) == Ok && !pen.is_null() {
        let mut fpts: Vec<PointF> = pts.iter().map(|p| PointF { X: p.x as f32, Y: p.y as f32 }).collect();
        ok = GdipDrawLines(graphics, pen, fpts.as_mut_ptr(), fpts.len() as i32) == Ok;
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(graphics);
    ok
}

unsafe fn gdip_logo_mark(dc: HDC, x: i32, y: i32, size: i32, ring: u32, dot: u32) -> bool {
    if !gdip_ready() || size <= 0 {
        return false;
    }
    let mut graphics = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut graphics) != Ok || graphics.is_null() {
        return false;
    }
    GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
    let s = |v: f32| v * size as f32 / 64.0;
    let mut pen = ptr::null_mut();
    let mut ok = false;
    if GdipCreatePen1(gdip_color(ring), s(5.2).max(1.8), UnitPixel, &mut pen) == Ok && !pen.is_null() {
        ok = GdipDrawArc(graphics, pen, x as f32 + s(15.0), y as f32 + s(15.0), s(34.0), s(34.0), -25.0, 295.0) == Ok;
        GdipDeletePen(pen);
    }
    let mut brush = ptr::null_mut();
    if ok && GdipCreateSolidFill(gdip_color(dot), &mut brush) == Ok && !brush.is_null() {
        let dr = s(4.8).max(2.0);
        GdipFillEllipse(graphics, brush as *mut GpBrush, x as f32 + s(50.0) - dr, y as f32 + s(14.0) - dr, dr * 2.0, dr * 2.0);
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    GdipDeleteGraphics(graphics);
    ok
}

unsafe fn gdip_text(dc: HDC, r: &RECT, s: &str, hfont: HFONT, color: u32, flags: u32) -> bool {
    if !gdip_ready() || s.is_empty() {
        return false;
    }

    let mut graphics = ptr::null_mut();
    let mut gpfont = ptr::null_mut();
    let mut format = ptr::null_mut();
    let mut brush = ptr::null_mut();
    if GdipCreateFromHDC(dc, &mut graphics) != Ok || graphics.is_null() {
        return false;
    }

    let old = SelectObject(dc, hfont);
    let font_status = GdipCreateFontFromDC(dc, &mut gpfont);
    SelectObject(dc, old);
    let status = if font_status == Ok
        && !gpfont.is_null()
        && GdipCreateStringFormat(0, 0, &mut format) == Ok
        && !format.is_null()
        && GdipCreateSolidFill(gdip_color(color), &mut brush) == Ok
        && !brush.is_null()
    {
        let no_wrap = if flags & DT_SINGLELINE_ != 0 { StringFormatFlagsNoWrap } else { 0 };
        let alignment = if flags & DT_CENTER_ != 0 { StringAlignmentCenter } else { StringAlignmentNear };
        let line_alignment = if flags & DT_VCENTER_ != 0 { StringAlignmentCenter } else { StringAlignmentNear };
        GdipSetTextRenderingHint(graphics, TextRenderingHintAntiAliasGridFit);
        GdipSetStringFormatFlags(format, no_wrap);
        GdipSetStringFormatAlign(format, alignment);
        GdipSetStringFormatLineAlign(format, line_alignment);
        if flags & DT_END_ELLIPSIS_ != 0 {
            GdipSetStringFormatTrimming(format, StringTrimmingEllipsisCharacter);
        }
        let wide = wide(s);
        let text_inset = if flags & DT_END_ELLIPSIS_ != 0 { 4.0 } else { 0.0 };
        let layout = RectF {
            X: r.left as f32 - text_inset,
            Y: r.top as f32,
            Width: (r.right - r.left).max(0) as f32 + text_inset * 2.0,
            Height: (r.bottom - r.top).max(0) as f32,
        };
        GdipDrawString(graphics, wide.as_ptr(), (wide.len() - 1) as i32, gpfont, &layout, format, brush as *const GpBrush)
    } else {
        GenericError
    };

    if !brush.is_null() {
        GdipDeleteBrush(brush as *mut GpBrush);
    }
    if !format.is_null() {
        GdipDeleteStringFormat(format);
    }
    if !gpfont.is_null() {
        GdipDeleteFont(gpfont);
    }
    GdipDeleteGraphics(graphics);
    status == Ok
}

fn gdip_color(color: u32) -> u32 {
    0xff00_0000 | ((color & 0xff) << 16) | (color & 0x00ff_00) | ((color >> 16) & 0xff)
}

pub unsafe fn text_width(dc: HDC, font: HFONT, s: &str) -> i32 {
    let localized = crate::i18n::text(s);
    text_width_raw(dc, font, &localized)
}

pub unsafe fn text_width_raw(dc: HDC, font: HFONT, s: &str) -> i32 {
    let w: Vec<u16> = s.encode_utf16().collect();
    let of = SelectObject(dc, font);
    let mut sz = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(dc, w.as_ptr(), w.len() as i32, &mut sz);
    SelectObject(dc, of);
    sz.cx
}

// ----------------------------------------------------------------------
// Gradients, translucency and clipping
// ----------------------------------------------------------------------

fn vertex(x: i32, y: i32, c: u32) -> TRIVERTEX {
    TRIVERTEX { x, y, Red: ((c & 0xff) as u16) << 8, Green: (((c >> 8) & 0xff) as u16) << 8, Blue: (((c >> 16) & 0xff) as u16) << 8, Alpha: 0 }
}

/// Vertical gradient from `top` to `bottom`.
pub unsafe fn vgradient(dc: HDC, r: &RECT, top: u32, bottom: u32) {
    let v = [vertex(r.left, r.top, top), vertex(r.right, r.bottom, bottom)];
    let mesh = GRADIENT_RECT { UpperLeft: 0, LowerRight: 1 };
    GradientFill(dc, v.as_ptr(), 2, &mesh as *const GRADIENT_RECT as *const c_void, 1, GRADIENT_FILL_RECT_V);
}

/// Blend `color` over the rectangle with an alpha running from `a_top` to `a_bottom`.
pub unsafe fn alpha_vgradient(dc: HDC, r: &RECT, color: u32, a_top: u8, a_bottom: u8) {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    if w <= 0 || h <= 0 {
        return;
    }
    let n = if a_top == a_bottom { 1 } else { h.min(256) };
    let mut bi: BITMAPINFO = mem::zeroed();
    bi.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = 1;
    bi.bmiHeader.biHeight = -n;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    let mut bits: *mut c_void = ptr::null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, 0, 0);
    if bmp == 0 || bits.is_null() {
        return;
    }
    let (cr, cg, cb) = (color & 0xff, (color >> 8) & 0xff, (color >> 16) & 0xff);
    let px = bits as *mut u32;
    for i in 0..n {
        let t = if n == 1 { 0.0 } else { i as f32 / (n - 1) as f32 };
        let a = (a_top as f32 + (a_bottom as f32 - a_top as f32) * t).round() as u32;
        // Premultiplied BGRA, as AlphaBlend wants it.
        *px.add(i as usize) = (a << 24) | ((cr * a / 255) << 16) | ((cg * a / 255) << 8) | (cb * a / 255);
    }
    let mdc = CreateCompatibleDC(dc);
    let old = SelectObject(mdc, bmp);
    let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
    AlphaBlend(dc, r.left, r.top, w, h, mdc, 0, 0, 1, n, bf);
    SelectObject(mdc, old);
    DeleteObject(bmp);
    DeleteDC(mdc);
}

/// Blend a flat `color` at `alpha` over the rectangle.
pub unsafe fn alpha_rect(dc: HDC, r: &RECT, color: u32, alpha: u8) {
    alpha_vgradient(dc, r, color, alpha, alpha);
}

/// Run `f` with the clip region intersected with a rounded rectangle.
pub unsafe fn clip_round(dc: HDC, r: &RECT, radius: i32, f: impl FnOnce()) {
    let rgn = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, radius * 2, radius * 2);
    clip_rgn(dc, rgn, f);
}

/// Run `f` with the clip region intersected with an ellipse.
pub unsafe fn clip_ellipse(dc: HDC, r: &RECT, f: impl FnOnce()) {
    let rgn = CreateEllipticRgn(r.left, r.top, r.right + 1, r.bottom + 1);
    clip_rgn(dc, rgn, f);
}

/// Run `f` with the clip region intersected with a polygon.
pub unsafe fn clip_polygon(dc: HDC, pts: &[POINT], f: impl FnOnce()) {
    let rgn = CreatePolygonRgn(pts.as_ptr(), pts.len() as i32, WINDING);
    clip_rgn(dc, rgn, f);
}

/// A diagonal glass reflection across the upper left of a rectangle.
pub unsafe fn reflection(dc: HDC, r: &RECT, alpha: u8) {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    let band = [POINT { x: r.left, y: r.top }, POINT { x: r.left + w * 70 / 100, y: r.top }, POINT { x: r.left, y: r.top + h * 50 / 100 }];
    clip_polygon(dc, &band, || alpha_vgradient(dc, &rect(r.left, r.top, w, h / 2), theme::WHITE, alpha, 0));
}

unsafe fn clip_rgn(dc: HDC, rgn: HRGN, f: impl FnOnce()) {
    let saved = CreateRectRgn(0, 0, 0, 0);
    let had = GetClipRgn(dc, saved);
    ExtSelectClipRgn(dc, rgn, RGN_AND);
    f();
    SelectClipRgn(dc, if had == 1 { saved } else { 0 });
    DeleteObject(rgn);
    DeleteObject(saved);
}

/// Soft drop shadow under a rounded rectangle.
pub unsafe fn shadow(dc: HDC, r: &RECT, radius: i32, spread: i32) {
    for i in 1..=spread {
        let rr = offset(&inset(r, -i, -i), 0, i);
        let a = (46 / spread).max(6) as u8;
        clip_round(dc, &rr, radius + i, || alpha_rect(dc, &rr, theme::BLACK, a));
    }
}

/// An elevated surface (DESIGN.md 3.4): an optional shadow, a 2 to 3 % vertical
/// gradient, a hairline highlight inside the top edge and a 1 px stroke.
/// That is the whole "glass" effect; there is no sheen.
pub unsafe fn glass(dc: HDC, r: &RECT, radius: i32, top: u32, bottom: u32, border: u32, spread: i32) {
    if spread > 0 {
        shadow(dc, r, radius, spread);
    }
    let w = r.right - r.left;
    clip_round(dc, r, radius, || {
        vgradient(dc, r, top, bottom);
        alpha_rect(dc, &rect(r.left + 1, r.top + 1, w - 2, 1), theme::WHITE, 10);
    });
    round(dc, r, radius, None, Some((border, 1)));
}

/// A crisp matte industrial card surface: flat dark elevation, 1 px stroke and a subtle top edge hairline.
pub unsafe fn card(dc: HDC, r: &RECT, radius: i32) {
    round(dc, r, radius, Some(theme::CARD), Some((theme::LINE, 1)));
    let w = r.right - r.left;
    if w > radius * 2 + 4 {
        fill(dc, &rect(r.left + radius, r.top + 1, w - radius * 2, 1), mix(theme::WHITE, theme::CARD, 0.05));
    }
}

/// Soft radial glow of `color` around (cx, cy).
pub unsafe fn glow(dc: HDC, cx: i32, cy: i32, radius: i32, color: u32, alpha: u8) {
    let rings = 6;
    for i in 0..rings {
        let rr = radius - radius * i / rings;
        let r = rect(cx - rr, cy - rr, rr * 2, rr * 2);
        clip_ellipse(dc, &r, || alpha_rect(dc, &r, color, (alpha as i32 / rings).max(1) as u8));
    }
}

/// Built-in line icons keep the window legible on systems without Segoe icons.
unsafe fn line_icon(dc: HDC, cx: i32, cy: i32, size: i32, ic: Icon, color: u32) {
    let p = |x: i32, y: i32| POINT { x: cx + (x - 8) * size / 16, y: cy + (y - 8) * size / 16 };
    let path = |points: &[(i32, i32)]| {
        let points: Vec<POINT> = points.iter().map(|&(x, y)| p(x, y)).collect();
        polyline(dc, &points, color, (size / 12).max(1));
    };
    let ring = |x: i32, y: i32, radius: i32| {
        let c = p(x, y);
        circle(dc, c.x, c.y, (radius * size / 16).max(1), None, Some((color, (size / 12).max(1))));
    };
    match ic {
        Icon::Mouse => {
            let a = p(3, 1);
            let b = p(13, 15);
            round(dc, &rect(a.x, a.y, b.x - a.x, b.y - a.y), size / 4, None, Some((color, 1)));
            path(&[(3, 6), (13, 6)]);
            path(&[(8, 1), (8, 6)]);
        }
        Icon::Speed => {
            ring(8, 8, 6);
            path(&[(8, 8), (12, 4)]);
        }
        Icon::Track => {
            ring(8, 8, 4);
            path(&[(8, 0), (8, 5)]);
            path(&[(8, 11), (8, 16)]);
            path(&[(0, 8), (5, 8)]);
            path(&[(11, 8), (16, 8)]);
        }
        Icon::Battery => {
            path(&[(1, 4), (13, 4), (13, 12), (1, 12), (1, 4)]);
            path(&[(15, 6), (15, 10)]);
            path(&[(4, 6), (4, 10)]);
            path(&[(7, 6), (7, 10)]);
        }
        Icon::Flag => {
            path(&[(3, 15), (3, 1), (13, 1), (11, 5), (13, 9), (3, 9)]);
        }
        Icon::Gear => {
            ring(8, 8, 4);
            ring(8, 8, 1);
            for (a, b) in [
                ((8, 0), (8, 3)),
                ((8, 13), (8, 16)),
                ((0, 8), (3, 8)),
                ((13, 8), (16, 8)),
                ((2, 2), (4, 4)),
                ((12, 12), (14, 14)),
                ((2, 14), (4, 12)),
                ((12, 4), (14, 2)),
            ] {
                path(&[a, b]);
            }
        }
        Icon::Search => {
            ring(6, 6, 5);
            path(&[(10, 10), (15, 15)]);
        }
        Icon::Folder => path(&[(1, 14), (1, 3), (6, 3), (8, 5), (15, 5), (15, 14), (1, 14)]),
        Icon::Refresh | Icon::Sync => {
            path(&[(13, 5), (10, 2), (5, 2), (2, 5), (2, 10), (5, 13), (11, 13), (14, 10)]);
            path(&[(13, 1), (13, 5), (9, 5)]);
        }
        Icon::Trash => {
            path(&[(2, 3), (14, 3)]);
            path(&[(5, 3), (5, 1), (11, 1), (11, 3)]);
            path(&[(4, 5), (5, 15), (11, 15), (12, 5)]);
        }
        Icon::Add => {
            path(&[(2, 8), (14, 8)]);
            path(&[(8, 2), (8, 14)]);
        }
        Icon::Close => {
            path(&[(3, 3), (13, 13)]);
            path(&[(13, 3), (3, 13)]);
        }
        Icon::Edit => path(&[(2, 14), (3, 10), (11, 2), (14, 5), (6, 13), (2, 14)]),
        Icon::Check => path(&[(2, 8), (6, 12), (14, 3)]),
        Icon::Info | Icon::Help => {
            ring(8, 8, 7);
            path(&[(8, 7), (8, 12)]);
            ring(8, 4, 1);
        }
        Icon::Wifi => {
            path(&[(1, 5), (4, 3), (8, 2), (12, 3), (15, 5)]);
            path(&[(4, 8), (8, 6), (12, 8)]);
            path(&[(6, 11), (8, 10), (10, 11)]);
            ring(8, 14, 1);
        }
        Icon::Keyboard => {
            path(&[(1, 3), (15, 3), (15, 13), (1, 13), (1, 3)]);
            for y in [6, 9] {
                for x in [4, 7, 10, 13] {
                    path(&[(x - 1, y), (x, y)]);
                }
            }
            path(&[(5, 11), (11, 11)]);
        }
        Icon::Record => {
            let c = p(8, 8);
            circle(dc, c.x, c.y, size / 3, Some(color), None);
        }
        Icon::Stop => path(&[(3, 3), (13, 3), (13, 13), (3, 13), (3, 3)]),
        Icon::Bolt => path(&[(9, 1), (3, 9), (8, 9), (7, 15), (14, 6), (9, 6), (9, 1)]),
        Icon::Warning => {
            path(&[(8, 1), (15, 14), (1, 14), (8, 1)]);
            path(&[(8, 6), (8, 9)]);
            ring(8, 12, 1);
        }
        Icon::Layers => {
            path(&[(1, 6), (8, 2), (15, 6), (8, 10), (1, 6)]);
            path(&[(1, 10), (8, 14), (15, 10)]);
        }
        Icon::Program => {
            path(&[(1, 2), (15, 2), (15, 14), (1, 14), (1, 2)]);
            path(&[(1, 5), (15, 5)]);
        }
        Icon::Power => {
            ring(8, 9, 6);
            path(&[(8, 0), (8, 8)]);
        }
        Icon::Document => {
            path(&[(3, 1), (10, 1), (14, 5), (14, 15), (3, 15), (3, 1)]);
            path(&[(10, 1), (10, 5), (14, 5)]);
            path(&[(5, 8), (11, 8)]);
            path(&[(5, 11), (11, 11)]);
        }
        Icon::Sliders => {
            for (y, x) in [(3, 5), (8, 11), (13, 7)] {
                path(&[(1, y), (15, y)]);
                ring(x, y, 2);
            }
        }
        Icon::Checklist => {
            for y in [3, 8, 13] {
                path(&[(1, y), (3, y + 1), (5, y - 2)]);
                path(&[(8, y), (15, y)]);
            }
        }
        Icon::Link => {
            ring(5, 10, 4);
            ring(11, 5, 4);
            path(&[(5, 10), (11, 5)]);
        }
        Icon::Play => path(&[(4, 2), (14, 8), (4, 14), (4, 2)]),
        Icon::Cable => {
            path(&[(4, 1), (4, 5), (12, 5), (12, 1)]);
            path(&[(3, 5), (3, 10), (8, 13), (13, 10), (13, 5)]);
            path(&[(8, 13), (8, 16)]);
        }
        Icon::ChevronRight => path(&[(5, 2), (11, 8), (5, 14)]),
        Icon::ChevronDown => path(&[(2, 5), (8, 11), (14, 5)]),
        Icon::Filter => path(&[(1, 2), (15, 2), (10, 8), (10, 14), (6, 14), (6, 8), (1, 2)]),
    }
}
