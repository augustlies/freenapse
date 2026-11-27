//! Render the real GDI pages under Windows/Wine, without a connected mouse.
//! Battery values and macro names below are explicit test fixtures, not device readings.
use super::*;
use std::sync::Mutex;

static GDI_TEST_LOCK: Mutex<()> = Mutex::new(());

#[test]
fn wrapped_chips_keep_indices_and_user_names() {
    let _guard = GDI_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    unsafe {
        let dc = GetDC(0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let fonts = Fonts::new(scale);
            let mut form = pages::Form::new(scale, dc, &fonts, (264.0 * scale) as i32, (660.0 * scale) as i32);
            let mut names: Vec<String> = (0..18).map(|i| format!("Default user macro {i}")).collect();
            names[..3].clone_from_slice(&["Default".into(), "Settings".into(), "Mouse".into()]);
            names[15] = "视频剪辑：复制选区并粘贴到时间线，保留原始宏名称".repeat(8);
            form.chips_wide_raw("Macro", &names, Some(15), Id::Option(0));
            let (widgets, _) = form.finish();
            let mut recovered = Vec::new();
            let mut selected_index = None;
            let mut rows = 0;
            for w in widgets {
                if let Kind::Chips { options, first, selected, xs } = w.kind {
                    rows += 1;
                    assert_eq!(first, recovered.len());
                    for (left, right) in xs {
                        assert!(left >= 0 && right <= w.rect.right - w.rect.left);
                    }
                    if let Some(i) = selected {
                        selected_index = Some(first + i);
                    }
                    recovered.extend(options);
                }
            }
            assert!(rows > 1);
            assert_eq!(recovered, names);
            assert_eq!(selected_index, Some(15));
            fonts.free();
        }
        ReleaseDC(0, dc);
    }
}

#[test]
fn action_buttons_wrap_inside_the_card() {
    let _guard = GDI_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    unsafe {
        let dc = GetDC(0);
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let fonts = Fonts::new(scale);
            let mut form = pages::Form::new(scale, dc, &fonts, (264.0 * scale) as i32, (660.0 * scale) as i32);
            let long = "Open config file ".repeat(40);
            form.section("Tray app");
            form.buttons(&[
                ("Open config file", Id::OpenConfig, false),
                ("Re-import from mouse", Id::Reimport, false),
                ("Re-apply everything", Id::Reapply, false),
                ("Refresh", Id::Refresh, false),
                (&long, Id::MacroRecord, true),
            ]);
            let (widgets, _) = form.finish();
            let buttons: Vec<_> = widgets.iter().filter(|w| matches!(w.kind, Kind::Button { .. })).collect();
            assert_eq!(buttons.len(), 5);
            let mut rows = std::collections::BTreeSet::new();
            for (i, button) in buttons.iter().enumerate() {
                assert!(button.rect.left >= (284.0 * scale) as i32);
                assert!(button.rect.right <= (904.0 * scale) as i32);
                rows.insert(button.rect.top);
                for other in &buttons[..i] {
                    assert!(button.rect.top >= other.rect.bottom || button.rect.left >= other.rect.right);
                }
            }
            assert!(rows.len() >= 2);
            fonts.free();
        }
        ReleaseDC(0, dc);
    }
}

#[test]
fn errors_and_warnings_wait_for_dismissal() {
    let _guard = GDI_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    for color in [ERR, WARN, ACCENT, MUTED] {
        let notice = Notice { title: "Test fixture".into(), detail: String::new(), color, at: Instant::now() - Duration::from_secs(60) };
        assert_eq!(notice.expired(), color != ERR && color != WARN);
    }
}

#[test]
fn read_failures_have_retry_and_recover_without_stale_battery() {
    let _guard = GDI_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    unsafe {
        let hwnd = create(0);
        assert_ne!(hwnd, 0);
        let ui = &mut *ui_from(hwnd);
        ui.reading = false;
        ui.page = Page::Power;
        for error in [
            HidError::NoResponse,
            HidError::NotFound,
            HidError::Win32("HidD_GetFeature", 5),
            HidError::Unsupported("battery query unsupported"),
            HidError::Status(crate::protocol::Status::Failure),
            HidError::BadStatus(0xff),
        ] {
            ui.battery = Some(Battery { percent: 54, charging: false, wired: false });
            let asleep = is_asleep_error(&error);
            let failed = !asleep && !matches!(error, HidError::NotFound);
            assert!(!ui.take_battery(Err(error)));
            assert_eq!(ui.asleep, asleep);
            assert_eq!(ui.read_error.is_some(), failed);
            assert!(ui.battery.is_none());
            ui.layout();
            assert!(ui.widgets.iter().any(|w| w.id == Id::Refresh && matches!(w.kind, Kind::Button { enabled: true, .. })));
            let height = ui.content_h;
            ui.reading = true;
            ui.layout();
            assert_eq!(ui.content_h, height, "retry must hold the connection panel's layout");
            assert!(!ui.widgets.iter().any(|w| w.id == Id::Refresh));
            ui.reading = false;
        }
        assert!(ui.take_battery(Ok(Battery { percent: 54, charging: false, wired: false })));
        assert!(ui.connected && !ui.asleep && ui.read_error.is_none());
        assert_eq!(ui.battery.unwrap().percent, 54);
        ui.layout();
        assert!(!ui.widgets.iter().any(|w| w.id == Id::Refresh));
        DestroyWindow(hwnd);
    }
}

unsafe fn save_bitmap(bits: *mut c_void, w: i32, h: i32, name: &str) {
    if let Ok(dir) = std::env::var("FREENAPSE_RENDER_DIR") {
        std::fs::create_dir_all(&dir).unwrap();
        let pixels = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
        let mut data = Vec::new();
        data.extend_from_slice(b"BM");
        data.extend_from_slice(&(54 + pixels.len() as u32).to_le_bytes());
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&54u32.to_le_bytes());
        data.extend_from_slice(&40u32.to_le_bytes());
        data.extend_from_slice(&w.to_le_bytes());
        data.extend_from_slice(&(-h).to_le_bytes());
        data.extend_from_slice(&1u16.to_le_bytes());
        data.extend_from_slice(&32u16.to_le_bytes());
        data.extend_from_slice(&[0; 24]);
        data.extend_from_slice(pixels);
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.bmp")), data).unwrap();
    }
}

#[test]
fn all_pages_render_at_supported_sizes_and_scales() {
    let _guard = GDI_TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    unsafe {
        let hwnd = create(0);
        assert_ne!(hwnd, 0);
        ShowWindow(hwnd, SW_HIDE);
        let ui = &mut *ui_from(hwnd);
        // A known model from the device table; all following readings are simulated.
        ui.spec = DeviceSpec::lookup(0x00c1);
        ui.wireless = ui.spec.wireless;
        let screen = GetDC(hwnd);
        let dc = CreateCompatibleDC(screen);
        for dpi in [96, 120, 144, 192] {
            ui.set_dpi(dpi);
            for (width, height) in [(980, 620), (980, 800), (1240, 620), (1240, 800)] {
                let (w, h) = (ui.s(width), ui.s(height));
                SetWindowPos(hwnd, 0, 0, 0, w + 16, h + 39, SWP_NOZORDER | SWP_NOACTIVATE);
                let (w, h) = ui.client_size();
                let mut info: BITMAPINFO = mem::zeroed();
                info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = w;
                info.bmiHeader.biHeight = -h;
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                let mut bits: *mut c_void = ptr::null_mut();
                let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, 0, 0);
                assert_ne!(bitmap, 0);
                let old = SelectObject(dc, bitmap);
                for state in ["Ready", "Disconnected", "Loading", "Error", "Asleep", "Overflow", "Keyboard"] {
                    ui.cfg = Config::default();
                    ui.last_good = ui.cfg.clone();
                    ui.status = None;
                    ui.sel_button = 0;
                    ui.reading = false;
                    ui.take_battery(Ok(Battery { percent: 54, charging: false, wired: false }));
                    match state {
                        "Disconnected" => {
                            ui.take_battery(Err(HidError::NotFound));
                        }
                        "Loading" => {
                            ui.take_battery(Err(HidError::NotFound));
                            ui.reading = true;
                        }
                        "Error" => {
                            ui.take_battery(Err(HidError::Win32("HidD_GetFeature", 5)));
                            ui.set_notice("Not saved to the mouse", "Check the connection, then retry.", ERR);
                        }
                        "Asleep" => {
                            ui.take_battery(Err(HidError::NoResponse));
                        }
                        "Keyboard" => {
                            ui.cfg.buttons.insert("left".into(), "key:ctrl+c".into());
                            ui.sel_button = 0;
                        }
                        "Overflow" => {
                            ui.cfg.macros = (0..18)
                                .map(|i| MacroConfig {
                                    id: i + 1,
                                    name: "视频剪辑：复制选区并粘贴到时间线，保留原始宏名称".repeat(6),
                                    events: vec!["press:a".into(), "delay:80".into()],
                                })
                                .collect();
                            ui.cfg.buttons.insert("back".into(), "macro:16".into());
                            ui.sel_button = ui.buttons().iter().position(|button| button.name == "back").unwrap();
                        }
                        _ => {}
                    }
                    for page in Page::TABS.into_iter().chain([Page::App]) {
                        ui.page = page;
                        ui.scroll = 0;
                        ui.layout();
                        if page == Page::Customize && matches!(state, "Overflow" | "Keyboard") {
                            let target = if state == "Keyboard" { Id::KeyPreset } else { Id::Option(0) };
                            let top = ui
                                .widgets
                                .iter()
                                .find_map(|w| {
                                    if state == "Keyboard" && w.id == target {
                                        Some(w.rect.top)
                                    } else if state == "Overflow" && w.id == target && matches!(&w.kind, Kind::Chips { selected: Some(_), .. }) {
                                        Some(w.rect.top)
                                    } else {
                                        None
                                    }
                                })
                                .expect("customize controls must be rendered");
                            ui.scroll = (top - ui.s(if state == "Keyboard" { 220 } else { 48 })).clamp(0, (ui.content_h - ui.view_h()).max(0));
                            ui.layout();
                        }
                        for widget in &ui.widgets {
                            assert!(widget.rect.right >= widget.rect.left, "{page:?} {state}");
                            if let Kind::Chips { xs, .. } = &widget.kind {
                                for (_, right) in xs {
                                    assert!(*right <= widget.rect.right - widget.rect.left, "{page:?} {state}");
                                }
                            }
                            if matches!(widget.kind, Kind::Button { .. }) {
                                assert!(widget.rect.left >= ui.content_left(), "{page:?} {state}");
                                assert!(widget.rect.right <= w - ui.s(MARGIN), "{page:?} {state}");
                            }
                        }
                        ui.draw_all(dc, w, h);
                        // Native EDIT controls paint separately from the GDI canvas.
                        for edit in ui.edits.iter().filter(|e| e.used) {
                            let mut bounds: RECT = mem::zeroed();
                            GetWindowRect(edit.hwnd, &mut bounds);
                            let mut origin = POINT { x: bounds.left, y: bounds.top };
                            ScreenToClient(hwnd, &mut origin);
                            let saved = SaveDC(dc);
                            IntersectClipRect(dc, ui.content_left(), ui.content_top(), w, ui.content_top() + ui.view_h());
                            SetViewportOrgEx(dc, origin.x, origin.y, ptr::null_mut());
                            SendMessageW(edit.hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
                            RestoreDC(dc, saved);
                        }
                        GdiFlush();
                        if dpi == 96
                            && height == 800
                            && ((width == 1240 && state == "Ready")
                                || (width == 980 && (page == Page::Power || page == Page::App || (page == Page::Customize && state == "Overflow")))
                                || (width == 1240 && page == Page::Customize && state == "Keyboard"))
                        {
                            save_bitmap(bits, w, h, &format!("{page:?}-{state}-{width}"));
                        }
                    }
                }
                SelectObject(dc, old);
                DeleteObject(bitmap);
            }
        }
        DeleteDC(dc);
        ReleaseDC(hwnd, screen);
        DestroyWindow(hwnd);
    }
}
