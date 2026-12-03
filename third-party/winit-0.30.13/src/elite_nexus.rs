use std::sync::Mutex;
#[cfg(any(x11_platform, wayland_platform))]
use std::sync::{Arc, Weak};

/// Monitor metadata exposed to Elite Nexus for multi-monitor overlay placement.
#[derive(Debug, Clone, PartialEq)]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub logical_x: i32,
    pub logical_y: i32,
    pub logical_width: u32,
    pub logical_height: u32,
    pub scale: f64,
    pub primary: bool,
}

static OVERLAY_MONITOR: Mutex<Option<String>> = Mutex::new(None);

pub fn set_overlay_monitor(id: Option<&str>) {
    *OVERLAY_MONITOR.lock().unwrap() = id.map(ToOwned::to_owned);
}

#[allow(dead_code)]
pub(crate) fn overlay_monitor() -> Option<String> {
    OVERLAY_MONITOR.lock().unwrap().clone()
}

#[cfg(wayland_platform)]
type WaylandMonitorList = Arc<Mutex<Vec<crate::platform_impl::wayland::MonitorHandle>>>;

#[cfg(wayland_platform)]
static WAYLAND_MONITORS: Mutex<Option<Weak<Mutex<Vec<crate::platform_impl::wayland::MonitorHandle>>>>> =
    Mutex::new(None);

#[cfg(wayland_platform)]
pub(crate) fn register_wayland_monitors(monitors: &WaylandMonitorList) {
    *WAYLAND_MONITORS.lock().unwrap() = Some(Arc::downgrade(monitors));
}

#[cfg(x11_platform)]
static X11_CONN: Mutex<Option<Weak<crate::platform_impl::x11::XConnection>>> = Mutex::new(None);

#[cfg(x11_platform)]
pub(crate) fn register_x11_conn(xconn: &Arc<crate::platform_impl::x11::XConnection>) {
    *X11_CONN.lock().unwrap() = Some(Arc::downgrade(xconn));
}

pub fn available_monitors() -> Vec<MonitorInfo> {
    let mut out = Vec::new();
    for m in available_monitors_raw() {
        if !out.iter().any(|existing: &MonitorInfo| existing.id == m.id) {
            out.push(m);
        }
    }
    out
}

fn available_monitors_raw() -> Vec<MonitorInfo> {
    #[cfg(windows_platform)]
    {
        let primary = crate::platform_impl::monitor::primary_monitor();
        crate::platform_impl::monitor::available_monitors()
            .into_iter()
            .filter_map(|m| {
                let size = m.size();
                if size.width == 0 || size.height == 0 {
                    return None;
                }
                let name = m.name().unwrap_or_default();
                let pos = m.position();
                let scale = m.scale_factor().max(0.1);
                Some(MonitorInfo {
                    id: name.clone(),
                    name,
                    description: None,
                    x: pos.x,
                    y: pos.y,
                    width: size.width,
                    height: size.height,
                    logical_x: (pos.x as f64 / scale).round() as i32,
                    logical_y: (pos.y as f64 / scale).round() as i32,
                    logical_width: (size.width as f64 / scale).round() as u32,
                    logical_height: (size.height as f64 / scale).round() as u32,
                    scale,
                    primary: m == primary,
                })
            })
            .collect()
    }
    #[cfg(macos_platform)]
    {
        let primary = crate::platform_impl::monitor::primary_monitor();
        crate::platform_impl::monitor::available_monitors()
            .into_iter()
            .filter_map(|m| {
                let size = m.size();
                if size.width == 0 || size.height == 0 {
                    return None;
                }
                let pos = m.position();
                let (logical_x, logical_y, logical_width, logical_height) = m.logical_bounds();
                let scale = m.scale_factor().max(0.1);
                Some(MonitorInfo {
                    id: m.uuid_string(),
                    name: m.name().unwrap_or_default(),
                    description: None,
                    x: pos.x,
                    y: pos.y,
                    width: size.width,
                    height: size.height,
                    logical_x,
                    logical_y,
                    logical_width,
                    logical_height,
                    scale,
                    primary: m == primary,
                })
            })
            .collect()
    }
    #[cfg(any(x11_platform, wayland_platform))]
    {
        #[cfg(wayland_platform)]
        {
            let weak = WAYLAND_MONITORS.lock().unwrap().clone();
            if let Some(monitors) = weak.and_then(|w| w.upgrade()) {
                use sctk::output::OutputData;
                use sctk::reexports::client::Proxy;

                let guard = monitors.lock().unwrap();
                return guard
                    .iter()
                    .filter_map(|m| {
                        let data = m.proxy.data::<OutputData>()?;
                        data.with_output_info(|info| {
                            let (width, height) = info
                                .modes
                                .iter()
                                .find(|mode| mode.current)
                                .map(|mode| {
                                    (
                                        mode.dimensions.0.max(0) as u32,
                                        mode.dimensions.1.max(0) as u32,
                                    )
                                })
                                .or_else(|| {
                                    info.logical_size
                                        .map(|(w, h)| (w.max(0) as u32, h.max(0) as u32))
                                })
                                .unwrap_or((0, 0));
                            let scale = info.scale_factor.max(1) as f64;
                            let (logical_x, logical_y) =
                                info.logical_position.unwrap_or(info.location);
                            let (logical_width, logical_height) = info
                                .logical_size
                                .filter(|&(w, h)| w > 0 && h > 0)
                                .map(|(w, h)| (w as u32, h as u32))
                                .unwrap_or((
                                    (width as f64 / scale).round() as u32,
                                    (height as f64 / scale).round() as u32,
                                ));
                            if width == 0
                                || height == 0
                                || logical_width == 0
                                || logical_height == 0
                            {
                                return None;
                            }
                            let name = info.name.clone().unwrap_or_default();
                            let id = if name.is_empty() {
                                format!("wayland-{}", info.id)
                            } else {
                                name.clone()
                            };
                            let description =
                                info.description.clone().filter(|s| !s.trim().is_empty());
                            Some(MonitorInfo {
                                id,
                                name,
                                description,
                                x: (logical_x as f64 * scale).round() as i32,
                                y: (logical_y as f64 * scale).round() as i32,
                                width,
                                height,
                                logical_x,
                                logical_y,
                                logical_width,
                                logical_height,
                                scale,
                                primary: false,
                            })
                        })
                    })
                    .collect();
            }
        }
        #[cfg(x11_platform)]
        {
            let weak = X11_CONN.lock().unwrap().clone();
            if let Some(xconn) = weak.and_then(|w| w.upgrade()) {
                return xconn
                    .available_monitors()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|m| {
                        if m.is_dummy() {
                            return None;
                        }
                        let size = m.size();
                        if size.width == 0 || size.height == 0 {
                            return None;
                        }
                        let name = m.name().unwrap_or_default();
                        let id = if name.is_empty() {
                            format!("x11-{}", m.native_identifier())
                        } else {
                            name.clone()
                        };
                        let pos = m.position();
                        let scale = m.scale_factor().max(0.1);
                        Some(MonitorInfo {
                            id,
                            name,
                            description: None,
                            x: pos.x,
                            y: pos.y,
                            width: size.width,
                            height: size.height,
                            logical_x: (pos.x as f64 / scale).round() as i32,
                            logical_y: (pos.y as f64 / scale).round() as i32,
                            logical_width: (size.width as f64 / scale).round() as u32,
                            logical_height: (size.height as f64 / scale).round() as u32,
                            scale,
                            primary: m.primary,
                        })
                    })
                    .collect();
            }
        }
        Vec::new()
    }
    #[cfg(not(any(windows_platform, macos_platform, x11_platform, wayland_platform)))]
    {
        Vec::new()
    }
}
