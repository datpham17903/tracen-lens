// Reserved API bindings: `gui_show_notification` and optional widget pointers.
#[allow(dead_code)]
mod api;
// `enabled` remains a convenience accessor for future hooks.
#[allow(dead_code)]
mod config;
mod hook_affinity;
mod hook_energy;
mod hook_sparks;
// `Resolver::lookups` remains a test-only cache diagnostic in non-test builds.
#[allow(dead_code)]
mod il2cpp;
mod sparks_layout;
mod ui_text;
mod updater;

use std::ffi::c_void;
use std::panic::catch_unwind;
use std::sync::Mutex;

struct HookInstallState {
    ui_text: bool,
    affinity: bool,
    energy: bool,
    sparks: bool,
}

impl HookInstallState {
    const fn new() -> Self {
        Self {
            ui_text: false,
            affinity: false,
            energy: false,
            sparks: false,
        }
    }

    fn all_installed(&self) -> bool {
        self.ui_text && self.affinity && self.energy && self.sparks
    }
}

static HOOKS_INSTALLED: Mutex<HookInstallState> = Mutex::new(HookInstallState::new());

#[repr(i32)]
pub enum InitResult {
    Error = 0,
    Ok = 1,
}

extern "C" fn on_menu_section(ui: *mut c_void, _userdata: *mut c_void) {
    let _ = catch_unwind(|| unsafe {
        let Some(a) = api::api() else { return };
        let heading = std::ffi::CString::new("Tracen Lens").unwrap();
        (a.gui_ui_heading)(ui, heading.as_ptr());
        (a.gui_ui_separator)(ui);

        let mut cfg = config::snapshot();
        let before = cfg.clone();

        let checkbox = |label: &str, value: &mut bool| {
            if let Ok(c) = std::ffi::CString::new(label) {
                (a.gui_ui_checkbox)(ui, c.as_ptr(), value as *mut bool);
            }
        };
        checkbox("Enabled", &mut cfg.enabled);
        checkbox("Show Parent Affinity score", &mut cfg.show_affinity);
        checkbox(
            "Show Affinity score on parent cards",
            &mut cfg.show_card_affinity,
        );
        checkbox("Show Career Energy (current / max)", &mut cfg.show_energy);
        checkbox(
            "Compact Sparks List (2 parents)",
            &mut cfg.compact_sparks_list,
        );
        checkbox(
            "Compact Sparks Detail (1 parent + GPs)",
            &mut cfg.compact_sparks_detail,
        );

        if cfg.show_affinity {
            layout_controls(
                a,
                ui,
                "Affinity",
                &mut cfg.affinity_font_size,
                &mut cfg.affinity_offset_x,
                &mut cfg.affinity_offset_y,
                config::DEFAULT_AFFINITY_FONT_SIZE,
            );
        }

        if cfg.show_energy {
            layout_controls(
                a,
                ui,
                "Energy",
                &mut cfg.energy_font_size,
                &mut cfg.energy_offset_x,
                &mut cfg.energy_offset_y,
                config::DEFAULT_ENERGY_FONT_SIZE,
            );
        }

        if cfg.compact_sparks_list || cfg.compact_sparks_detail {
            sparks_controls(a, ui, &mut cfg.sparks_font_scale);
        }

        (a.gui_ui_separator)(ui);
        checkbox("Debug logging", &mut cfg.debug_log);

        if let Ok(note) = std::ffi::CString::new(
            "Passive UI overlay: reads in-memory game values only; makes no network calls.",
        ) {
            (a.gui_ui_small)(ui, note.as_ptr());
        }

        update_controls(a, ui, &mut cfg);

        if cfg != before {
            if let Ok(mut g) = config::state().write() {
                *g = cfg.clone();
            }
            let dir = (a.hachimi_get_base_dir)();
            if !dir.is_null() {
                if let Ok(s) = std::ffi::CStr::from_ptr(dir).to_str() {
                    if let Err(e) = cfg.save(std::path::Path::new(s)) {
                        api::log_warn(&format!("config save failed: {e}"));
                    }
                }
            }
        }
    });
}

unsafe fn layout_controls(
    a: &api::Api,
    ui: *mut c_void,
    prefix: &str,
    font_size: &mut i32,
    offset_x: &mut f32,
    offset_y: &mut f32,
    default_font_size: i32,
) {
    const FONT_STEP: i32 = 2;
    const OFFSET_STEP: f32 = 4.0;

    let button = |label: String| -> bool {
        std::ffi::CString::new(label)
            .map(|c| (a.gui_ui_button)(ui, c.as_ptr()))
            .unwrap_or(false)
    };

    if let Ok(summary) = std::ffi::CString::new(format!(
        "{prefix} font: {} | offset: ({:.0}, {:.0})",
        *font_size, *offset_x, *offset_y
    )) {
        (a.gui_ui_label)(ui, summary.as_ptr());
    }

    if button(format!("{prefix} font -")) {
        *font_size = config::clamp_font_size(*font_size - FONT_STEP);
    }
    if button(format!("{prefix} font +")) {
        *font_size = config::clamp_font_size(*font_size + FONT_STEP);
    }
    if button(format!("{prefix} X -")) {
        *offset_x = config::clamp_offset(*offset_x - OFFSET_STEP);
    }
    if button(format!("{prefix} X +")) {
        *offset_x = config::clamp_offset(*offset_x + OFFSET_STEP);
    }
    if button(format!("{prefix} Y -")) {
        *offset_y = config::clamp_offset(*offset_y - OFFSET_STEP);
    }
    if button(format!("{prefix} Y +")) {
        *offset_y = config::clamp_offset(*offset_y + OFFSET_STEP);
    }
    if button(format!("Reset {prefix} layout")) {
        *font_size = default_font_size;
        *offset_x = 0.0;
        *offset_y = 0.0;
    }
}

unsafe fn sparks_controls(a: &api::Api, ui: *mut c_void, scale: &mut f32) {
    const SCALE_STEP: f32 = 0.05;
    let button = |label: &str| -> bool {
        std::ffi::CString::new(label)
            .map(|c| (a.gui_ui_button)(ui, c.as_ptr()))
            .unwrap_or(false)
    };

    if let Ok(summary) = std::ffi::CString::new(format!("Sparks text scale: {:.2}x", *scale)) {
        (a.gui_ui_label)(ui, summary.as_ptr());
    }
    if button("Sparks text -") {
        *scale = config::clamp_sparks_scale(((*scale - SCALE_STEP) * 100.0).round() / 100.0);
    }
    if button("Sparks text +") {
        *scale = config::clamp_sparks_scale(((*scale + SCALE_STEP) * 100.0).round() / 100.0);
    }
    if button("Reset Sparks scale") {
        *scale = config::DEFAULT_SPARKS_SCALE;
    }
}

unsafe fn update_controls(a: &api::Api, ui: *mut c_void, cfg: &mut config::Config) {
    (a.gui_ui_separator)(ui);

    if let Ok(line) = std::ffi::CString::new(updater::status_line()) {
        (a.gui_ui_label)(ui, line.as_ptr());
    }

    if let Ok(label) = std::ffi::CString::new("Check for updates") {
        if (a.gui_ui_button)(ui, label.as_ptr()) {
            updater::check_async();
        }
    }

    // Only offer the download once a check actually found something newer.
    if matches!(updater::status(), updater::Status::Available { .. }) {
        if let Ok(label) = std::ffi::CString::new("Download update") {
            if (a.gui_ui_button)(ui, label.as_ptr()) {
                updater::download_async();
            }
        }
    }

    if let Ok(c) = std::ffi::CString::new("Check for updates on startup") {
        (a.gui_ui_checkbox)(
            ui,
            c.as_ptr(),
            &mut cfg.check_updates_on_startup as *mut bool,
        );
    }
    if let Ok(c) = std::ffi::CString::new("Auto-download updates") {
        (a.gui_ui_checkbox)(ui, c.as_ptr(), &mut cfg.auto_download_updates as *mut bool);
    }
    if let Ok(note) = std::ffi::CString::new(
        "Off by default: the game loads this DLL with full privileges, so new code is your call.",
    ) {
        (a.gui_ui_small)(ui, note.as_ptr());
    }
}

fn load_config() {
    let Some(a) = api::api() else { return };
    unsafe {
        let dir = (a.hachimi_get_base_dir)();
        if dir.is_null() {
            api::log_warn("config load skipped: Hachimi base directory is unavailable");
            return;
        }
        let Ok(dir) = std::ffi::CStr::from_ptr(dir).to_str() else {
            api::log_warn("config load skipped: Hachimi base directory is not valid UTF-8");
            return;
        };
        let cfg = config::Config::load(std::path::Path::new(dir));
        match config::state().write() {
            Ok(mut state) => *state = cfg,
            Err(_) => api::log_error("config load failed: configuration lock is poisoned"),
        }
    }
}

fn install_all(reason: &str) {
    let mut already_done = match HOOKS_INSTALLED.lock() {
        Ok(state) => state,
        Err(poisoned) => {
            api::log_warn("hooks: install state lock was poisoned; retrying");
            poisoned.into_inner()
        }
    };
    if already_done.all_installed() {
        api::log_debug(&format!("hooks already installed (trigger: {reason})"));
        return;
    }

    if !already_done.ui_text {
        already_done.ui_text = catch_unwind(ui_text::init).unwrap_or_else(|_| {
            api::log_error("ui_text initialization panicked; a later trigger will retry");
            false
        });
    }
    if !already_done.affinity {
        already_done.affinity = catch_unwind(hook_affinity::install).unwrap_or_else(|_| {
            api::log_error("affinity hook installation panicked; a later trigger will retry");
            false
        });
    }
    if !already_done.energy {
        already_done.energy = catch_unwind(hook_energy::install).unwrap_or_else(|_| {
            api::log_error("energy hook installation panicked; a later trigger will retry");
            false
        });
    }
    if !already_done.sparks {
        already_done.sparks = catch_unwind(hook_sparks::install).unwrap_or_else(|_| {
            api::log_error("sparks hook installation panicked; a later trigger will retry");
            false
        });
    }

    let tag = |ok: bool| if ok { "ok" } else { "failed" };
    api::log_info(&format!(
        "hooks: ui_text={} affinity={} energy={} sparks={} (trigger: {reason})",
        tag(already_done.ui_text),
        tag(already_done.affinity),
        tag(already_done.energy),
        tag(already_done.sparks),
    ));
}

unsafe extern "C" fn on_game_initialized(_userdata: *mut c_void) {
    let _ = catch_unwind(|| {
        load_config();
        install_all("game initialized");
    });
}

#[no_mangle]
pub extern "C" fn hachimi_init_v3(get_api: api::GetApiFn, version: i32) -> InitResult {
    let result = catch_unwind(|| unsafe {
        if !api::supports_version(version) {
            return InitResult::Error;
        }
        match api::init(get_api) {
            Ok(()) => {}
            Err(missing) => {
                // No log function may exist yet, so this is best-effort only.
                let _ = missing;
                return InitResult::Error;
            }
        }
        api::log_info(concat!(
            "Tracen Lens v",
            env!("CARGO_PKG_VERSION"),
            " initialized"
        ));
        // Swap in a previously downloaded build before anything else touches the
        // filesystem. It takes effect on the next launch, not this one.
        updater::apply_staged_update();
        load_config();
        if let Some(a) = api::api() {
            (a.gui_register_menu_section)(Some(on_menu_section), std::ptr::null_mut());
            let registered = (a.hachimi_register_on_game_initialized)(
                Some(on_game_initialized),
                std::ptr::null_mut(),
            );
            if registered {
                api::log_info("game-initialized callback registered as hook-install fallback");
            } else {
                api::log_error("game-initialized callback registration failed");
            }
        }
        install_all("plugin init");
        if config::snapshot().check_updates_on_startup {
            // Runs on its own thread; never blocks init or the game.
            updater::check_async();
        }
        InitResult::Ok
    });
    result.unwrap_or(InitResult::Error)
}
