//! Hiroi's icon in the system tray while it runs in the background (the Kotlin app's Tray.kt): a
//! click opens its window, its menu reads the screen, opens a picture or quits. A
//! StatusNotifierItem with a com.canonical.dbusmenu menu (ksni, on zbus and our tokio), so it's
//! crisp and themed on KDE and other desktops with a host for them. The Kotlin app falls back to
//! Java's own tray icon; GTK 4 has none, so without a host there's no icon (the window stays).

use gtk::cairo;
use gtk::glib;
use ksni::menu::{MenuItem, StandardItem};
use ksni::{Icon, ToolTip, TrayMethods};
use tokio::sync::mpsc;

use crate::runtime;

/// What the tray asks for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Capture,
    Show,
    OpenPicture,
    Quit,
}

struct HiroiTray {
    actions: mpsc::UnboundedSender<Action>,
    icons: Vec<Icon>,
}

impl ksni::Tray for HiroiTray {
    fn id(&self) -> String {
        "hiroi".into()
    }

    fn title(&self) -> String {
        "Hiroi".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        self.icons
            .iter()
            .map(|it| Icon {
                width: it.width,
                height: it.height,
                data: it.data.clone(),
            })
            .collect()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: "Hiroi".into(),
            description: "Reads the Japanese on the screen".into(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.actions.send(Action::Show);
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        let _ = self.actions.send(Action::Capture);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let item = |label: &str, action: Action| {
            MenuItem::Standard(StandardItem {
                label: label.into(),
                activate: Box::new(move |tray: &mut HiroiTray| {
                    let _ = tray.actions.send(action);
                }),
                ..Default::default()
            })
        };
        vec![
            item("Read the screen", Action::Capture),
            item("Open Hiroi", Action::Show),
            item("Open a picture…", Action::OpenPicture),
            MenuItem::Separator,
            item("Quit", Action::Quit),
        ]
    }
}

/// Shows the icon; `on_action` gets what it's asked on GTK's thread (call this there). Logs and
/// does nothing if there's no StatusNotifierItem host.
pub fn show(on_action: impl Fn(Action) + 'static) {
    let (actions, mut asked) = mpsc::unbounded_channel();
    let icons = [22, 32, 48, 64].into_iter().filter_map(icon).collect();
    let tray = HiroiTray { actions, icons };
    runtime::runtime().spawn(async move {
        match tray.spawn().await {
            // Kept running for the app's life
            Ok(handle) => std::mem::forget(handle),
            Err(error) => log::info!("No tray icon (no StatusNotifierItem host): {error}"),
        }
    });
    glib::spawn_future_local(async move {
        while let Some(action) = asked.recv().await {
            on_action(action);
        }
    });
}

/// 拾 from Noto Sans CJK JP Bold (SIL Open Font License), as the app's ic_launcher_foreground,
/// on a 108-unit square
pub const ICON_PATH: &str = "M35.62 29V39.05H29.19V44.96H35.62V54.59C32.91 55.28 30.41 55.81 28.34 56.23L29.93 62.4L35.62 60.86V72.3C35.62 73.04 35.3 73.31 34.61 73.31C33.92 73.31 31.74 73.31 29.66 73.2C30.41 74.85 31.21 77.35 31.42 79C35.14 79 37.64 78.79 39.45 77.83C41.21 76.93 41.74 75.33 41.74 72.3V59.21L47.48 57.56L46.74 51.82L41.74 53.1V44.96H45.84L44.35 46.02C45.52 47.4 47.01 49.8 47.7 51.45C49.4 50.28 50.99 48.89 52.54 47.4V51.71H71.1V47.09C72.7 48.68 74.4 50.12 76.05 51.29C77.01 49.32 78.39 46.98 79.66 45.38C74.03 42.14 68.34 35.38 64.56 29.05H58.55C56.31 33.79 51.79 39.96 46.85 44.11V39.05H41.74V29ZM61.79 35.54C63.76 38.79 66.74 42.67 70.09 46.07H53.87C57.16 42.67 59.93 38.84 61.79 35.54ZM49.29 57.03V78.95H55.41V77.03H68.34V78.79H74.77V57.03ZM55.41 71.23V62.83H68.34V71.23Z";

/// The path's commands: M, L, H, V, C and Z, absolute, as the icon has them
fn trace(context: &cairo::Context, path: &str) {
    let mut numbers: Vec<f64> = Vec::new();
    let mut command = ' ';
    let (mut x, mut y) = (0.0, 0.0);
    let run = |command: char, numbers: &mut Vec<f64>, x: &mut f64, y: &mut f64| {
        match command {
            'M' | 'L' => {
                for pair in numbers.as_chunks::<2>().0 {
                    (*x, *y) = (pair[0], pair[1]);
                    if command == 'M' {
                        context.move_to(*x, *y)
                    } else {
                        context.line_to(*x, *y)
                    }
                }
            }
            'H' => numbers.iter().for_each(|&it| {
                *x = it;
                context.line_to(*x, *y);
            }),
            'V' => numbers.iter().for_each(|&it| {
                *y = it;
                context.line_to(*x, *y);
            }),
            'C' => {
                for c in numbers.as_chunks::<6>().0 {
                    context.curve_to(c[0], c[1], c[2], c[3], c[4], c[5]);
                    (*x, *y) = (c[4], c[5]);
                }
            }
            'Z' => context.close_path(),
            _ => {}
        }
        numbers.clear();
    };
    let mut token = String::new();
    for c in path.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || c == '.' || (c == '-' && token.is_empty()) {
            token.push(c);
            continue;
        }
        if !token.is_empty() {
            numbers.push(token.parse().unwrap_or(0.0));
            token.clear();
        }
        if c == '-' {
            token.push(c);
        } else if c.is_ascii_alphabetic() {
            run(command, &mut numbers, &mut x, &mut y);
            command = c;
            if c == 'Z' {
                run('Z', &mut numbers, &mut x, &mut y);
                command = ' ';
            }
        }
    }
    run(command, &mut numbers, &mut x, &mut y);
}

/// 拾 on Hiroi's blue at `size`, as a StatusNotifierItem wants it: ARGB32 in network byte order
pub fn icon(size: i32) -> Option<Icon> {
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).ok()?;
    {
        let context = cairo::Context::new(&surface).ok()?;
        let s = f64::from(size) / 108.0;
        context.scale(s, s);
        // The rounded square, #1E3A5F, corners as the app's (28 of 108 across)
        let r = 14.0;
        context.new_sub_path();
        context.arc(108.0 - r, r, r, -std::f64::consts::FRAC_PI_2, 0.0);
        context.arc(108.0 - r, 108.0 - r, r, 0.0, std::f64::consts::FRAC_PI_2);
        context.arc(r, 108.0 - r, r, std::f64::consts::FRAC_PI_2, std::f64::consts::PI);
        context.arc(r, r, r, std::f64::consts::PI, 1.5 * std::f64::consts::PI);
        context.close_path();
        context.set_source_rgb(0x1e as f64 / 255.0, 0x3a as f64 / 255.0, 0x5f as f64 / 255.0);
        context.fill().ok()?;
        trace(&context, ICON_PATH);
        context.set_fill_rule(cairo::FillRule::Winding);
        context.set_source_rgb(1.0, 1.0, 1.0);
        context.fill().ok()?;
    }
    surface.flush();
    let stride = surface.stride() as usize;
    let data = surface.data().ok()?;
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size as usize {
        for x in 0..size as usize {
            // Cairo's ARGB32: a native-endian u32, alpha premultiplied
            let i = y * stride + x * 4;
            let pixel = u32::from_ne_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
            let a = (pixel >> 24) as u8;
            let unpremultiply = |c: u32| {
                if a == 0 {
                    0
                } else {
                    ((c & 0xff) * 255 / u32::from(a)).min(255) as u8
                }
            };
            out.extend_from_slice(&[a, unpremultiply(pixel >> 16), unpremultiply(pixel >> 8), unpremultiply(pixel)]);
        }
    }
    Some(Icon {
        width: size,
        height: size,
        data: out,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icon_is_white_on_blue() {
        let icon = super::icon(64).unwrap();
        assert_eq!(icon.data.len(), 64 * 64 * 4);
        let pixel = |x: usize, y: usize| &icon.data[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4];
        // A corner is outside the rounded square; the middle of the edge is blue
        assert_eq!(pixel(0, 0)[0], 0);
        assert_eq!(pixel(32, 2), &[0xff, 0x1e, 0x3a, 0x5f]);
        // Some of 拾's strokes are white
        let white = (0..64 * 64)
            .filter(|i| icon.data[i * 4..i * 4 + 4] == [0xff, 0xff, 0xff, 0xff])
            .count();
        assert!(white > 200, "{white} white pixels");
    }
}
