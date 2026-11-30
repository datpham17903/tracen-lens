use std::ffi::{c_char, c_void, CString};
use std::sync::OnceLock;

pub type GetApiFn = extern "C" fn(name: *const c_char) -> *mut c_void;

pub type LogFn = unsafe extern "C" fn(level: i32, target: *const c_char, message: *const c_char);
pub type UiTextFn = unsafe extern "C" fn(ui: *mut c_void, text: *const c_char) -> bool;
pub type UiSeparatorFn = unsafe extern "C" fn(ui: *mut c_void) -> bool;
pub type UiCheckboxFn =
    unsafe extern "C" fn(ui: *mut c_void, text: *const c_char, value: *mut bool) -> bool;
pub type UiColoredLabelFn =
    unsafe extern "C" fn(ui: *mut c_void, r: u8, g: u8, b: u8, a: u8, text: *const c_char) -> bool;
pub type UiTextEditSinglelineFn =
    unsafe extern "C" fn(ui: *mut c_void, buffer: *mut c_char, buffer_len: usize) -> bool;
pub type UiComboMenuFn = unsafe extern "C" fn(
    ui: *mut c_void,
    id: *const c_char,
    selected_index: *mut i32,
    items: *const *const c_char,
    item_count: usize,
    search_term: *mut c_char,
    search_term_len: usize,
) -> bool;
pub type RegisterSectionFn = unsafe extern "C" fn(
    callback: Option<extern "C" fn(*mut c_void, *mut c_void)>,
    userdata: *mut c_void,
) -> bool;
pub type NotifyFn = unsafe extern "C" fn(message: *const c_char) -> bool;
pub type GetDirFn = unsafe extern "C" fn() -> *const c_char;
pub type InstanceFn = unsafe extern "C" fn() -> *const c_void;
pub type GetInterceptorFn = unsafe extern "C" fn(this: *const c_void) -> *const c_void;
pub type HookFn = unsafe extern "C" fn(
    this: *const c_void,
    orig_addr: *mut c_void,
    hook_addr: *mut c_void,
) -> *mut c_void;
pub type TrampolineFn =
    unsafe extern "C" fn(this: *const c_void, hook_addr: *mut c_void) -> *mut c_void;
pub type GetImageFn = unsafe extern "C" fn(name: *const c_char) -> *const c_void;
pub type GetClassFn = unsafe extern "C" fn(
    image: *const c_void,
    namespace: *const c_char,
    name: *const c_char,
) -> *mut c_void;
pub type NestedClassFn =
    unsafe extern "C" fn(class: *mut c_void, name: *const c_char) -> *mut c_void;
pub type MethodAddrFn =
    unsafe extern "C" fn(class: *mut c_void, name: *const c_char, argc: i32) -> *mut c_void;
pub type FieldFromNameFn =
    unsafe extern "C" fn(class: *mut c_void, name: *const c_char) -> *mut c_void;
pub type GetFieldValueFn =
    unsafe extern "C" fn(obj: *mut c_void, field: *mut c_void, out_value: *mut c_void);
pub type SetFieldValueFn =
    unsafe extern "C" fn(obj: *mut c_void, field: *mut c_void, value: *const c_void);
pub type StringNewFn = unsafe extern "C" fn(text: *const c_char) -> *mut c_void;
pub type StringCharsFn = unsafe extern "C" fn(s: *mut c_void) -> *mut u16;
pub type StringLengthFn = unsafe extern "C" fn(s: *mut c_void) -> i32;
pub type RegisterGameInitFn = unsafe extern "C" fn(
    callback: Option<unsafe extern "C" fn(*mut c_void)>,
    userdata: *mut c_void,
) -> bool;

pub struct Api {
    pub log: LogFn,
    pub gui_register_menu_section: RegisterSectionFn,
    pub gui_ui_heading: UiTextFn,
    pub gui_ui_label: UiTextFn,
    pub gui_ui_small: UiTextFn,
    pub gui_ui_button: UiTextFn,
    pub gui_ui_checkbox: UiCheckboxFn,
    pub gui_ui_separator: UiSeparatorFn,
    pub gui_ui_colored_label: Option<UiColoredLabelFn>,
    pub gui_ui_text_edit_singleline: Option<UiTextEditSinglelineFn>,
    pub gui_ui_combo_menu: Option<UiComboMenuFn>,
    pub gui_show_notification: NotifyFn,
    pub hachimi_get_base_dir: GetDirFn,
    pub hachimi_instance: InstanceFn,
    pub hachimi_get_interceptor: GetInterceptorFn,
    pub interceptor_hook: HookFn,
    pub interceptor_get_trampoline_addr: TrampolineFn,
    pub il2cpp_get_assembly_image: GetImageFn,
    pub il2cpp_get_class: GetClassFn,
    pub il2cpp_find_nested_class: NestedClassFn,
    pub il2cpp_get_method_addr: MethodAddrFn,
    pub il2cpp_get_field_from_name: FieldFromNameFn,
    pub il2cpp_get_field_value: GetFieldValueFn,
    pub il2cpp_set_field_value: SetFieldValueFn,
    pub il2cpp_string_new: StringNewFn,
    pub il2cpp_string_chars: StringCharsFn,
    pub il2cpp_string_length: StringLengthFn,
    pub hachimi_register_on_game_initialized: RegisterGameInitFn,
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

static API: OnceLock<Api> = OnceLock::new();

pub fn supports_version(version: i32) -> bool {
    version >= 3
}

/// Resolve one symbol by name. Returns None when the host does not provide it.
unsafe fn sym(get_api: GetApiFn, name: &str) -> Option<*mut c_void> {
    let c = CString::new(name).ok()?;
    let p = get_api(c.as_ptr());
    if p.is_null() {
        None
    } else {
        Some(p)
    }
}

/// Resolve every required symbol. Returns the list of missing names on failure so
/// the caller can log exactly what the host did not provide.
#[allow(clippy::missing_transmute_annotations)]
pub unsafe fn init(get_api: GetApiFn) -> Result<(), Vec<&'static str>> {
    let names: [&'static str; 25] = [
        "log",
        "gui_register_menu_section",
        "gui_ui_heading",
        "gui_ui_label",
        "gui_ui_small",
        "gui_ui_button",
        "gui_ui_checkbox",
        "gui_ui_separator",
        "gui_show_notification",
        "hachimi_get_base_dir",
        "hachimi_instance",
        "hachimi_get_interceptor",
        "interceptor_hook",
        "interceptor_get_trampoline_addr",
        "il2cpp_get_assembly_image",
        "il2cpp_get_class",
        "il2cpp_find_nested_class",
        "il2cpp_get_method_addr",
        "il2cpp_get_field_from_name",
        "il2cpp_get_field_value",
        "il2cpp_set_field_value",
        "il2cpp_string_new",
        "il2cpp_string_chars",
        "il2cpp_string_length",
        "hachimi_register_on_game_initialized",
    ];
    let mut ptrs = Vec::with_capacity(names.len());
    let mut missing = Vec::new();
    for n in names {
        match sym(get_api, n) {
            Some(p) => ptrs.push(p),
            None => missing.push(n),
        }
    }
    if !missing.is_empty() {
        return Err(missing);
    }
    // These widgets were added after the initial menu integration. An older
    // Hachimi can still run the plugin without the corresponding tint control.
    let colored_label = sym(get_api, "gui_ui_colored_label");
    let text_edit_singleline = sym(get_api, "gui_ui_text_edit_singleline");
    let combo_menu = sym(get_api, "gui_ui_combo_menu");
    // Order matches `names` above; transmute each to its typed signature.
    let api = Api {
        log: std::mem::transmute(ptrs[0]),
        gui_register_menu_section: std::mem::transmute(ptrs[1]),
        gui_ui_heading: std::mem::transmute(ptrs[2]),
        gui_ui_label: std::mem::transmute(ptrs[3]),
        gui_ui_small: std::mem::transmute(ptrs[4]),
        gui_ui_button: std::mem::transmute(ptrs[5]),
        gui_ui_checkbox: std::mem::transmute(ptrs[6]),
        gui_ui_separator: std::mem::transmute(ptrs[7]),
        gui_ui_colored_label: colored_label.map(|p| std::mem::transmute(p)),
        gui_ui_text_edit_singleline: text_edit_singleline.map(|p| std::mem::transmute(p)),
        gui_ui_combo_menu: combo_menu.map(|p| std::mem::transmute(p)),
        gui_show_notification: std::mem::transmute(ptrs[8]),
        hachimi_get_base_dir: std::mem::transmute(ptrs[9]),
        hachimi_instance: std::mem::transmute(ptrs[10]),
        hachimi_get_interceptor: std::mem::transmute(ptrs[11]),
        interceptor_hook: std::mem::transmute(ptrs[12]),
        interceptor_get_trampoline_addr: std::mem::transmute(ptrs[13]),
        il2cpp_get_assembly_image: std::mem::transmute(ptrs[14]),
        il2cpp_get_class: std::mem::transmute(ptrs[15]),
        il2cpp_find_nested_class: std::mem::transmute(ptrs[16]),
        il2cpp_get_method_addr: std::mem::transmute(ptrs[17]),
        il2cpp_get_field_from_name: std::mem::transmute(ptrs[18]),
        il2cpp_get_field_value: std::mem::transmute(ptrs[19]),
        il2cpp_set_field_value: std::mem::transmute(ptrs[20]),
        il2cpp_string_new: std::mem::transmute(ptrs[21]),
        il2cpp_string_chars: std::mem::transmute(ptrs[22]),
        il2cpp_string_length: std::mem::transmute(ptrs[23]),
        hachimi_register_on_game_initialized: std::mem::transmute(ptrs[24]),
    };
    if API.set(api).is_ok() {
        if colored_label.is_none() {
            log_warn("optional API symbol missing: gui_ui_colored_label; tint swatch disabled");
        }
        if text_edit_singleline.is_none() {
            log_warn(
                "optional API symbol missing: gui_ui_text_edit_singleline; tint hex editor disabled",
            );
        }
        if combo_menu.is_none() {
            log_warn("optional API symbol missing: gui_ui_combo_menu; tint presets disabled");
        }
    }
    Ok(())
}

pub fn api() -> Option<&'static Api> {
    API.get()
}

pub fn log(level: i32, msg: &str) {
    if let Some(a) = api() {
        if let (Ok(tag), Ok(m)) = (CString::new("TracenLens"), CString::new(msg)) {
            unsafe { (a.log)(level, tag.as_ptr(), m.as_ptr()) };
        }
    }
}

pub fn log_info(msg: &str) {
    log(3, msg);
}
pub fn log_warn(msg: &str) {
    log(2, msg);
}
pub fn log_error(msg: &str) {
    log(1, msg);
}
pub fn log_debug(msg: &str) {
    log(4, msg);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_gate_requires_v3() {
        assert!(!supports_version(0));
        assert!(!supports_version(2));
        assert!(supports_version(3));
        assert!(supports_version(4));
    }
}
