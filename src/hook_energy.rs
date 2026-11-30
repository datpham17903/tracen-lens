//! Display `current / max` energy (plus training preview `+/-` delta) centered
//! inside the inner 7-color Career energy bar.

use crate::api;
use crate::config;
use crate::il2cpp::{self, Ptr};
use crate::ui_text::{self, LabelSpec, LocalBounds, TEXT_ANCHOR_MIDDLE_CENTER};
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::catch_unwind;
use std::sync::{Mutex, OnceLock};

const UMA_IMAGES: [&str; 2] = ["umamusume", "umamusume.dll"];
const PLUGINS_IMAGES: [&str; 2] = ["Plugins", "Plugins.dll"];
const NS: &str = "Gallop";
const CHILD_NAME: &str = "TracenLens_EnergyLabel";

const BASE_OUTER_WIDTH: f32 = 533.0;
const ENERGY_HEAD_LEFT: f32 = 103.0;
const GAUGE_CAP_RIGHT: f32 = 6.0;
const EXTRA_WIDTH_PER_HP: f32 = 89.0 / 20.0; // 4.45 local units per max HP above 100
const DEFAULT_BAR_MIN_X: f32 = -313.7;
const DEFAULT_BAR_CENTER_Y: f32 = -2.1;
const INNER_BAR_Y_BIAS: f32 = 2.0; // compensates for bottom drop shadow in Flash bounds
const MIN_VALID_OUTER_WIDTH: f32 = 480.0;
const MAX_WIDTH_OVERFLOW_TOLERANCE: f32 = 40.0;
const UNSTRETCHED_WIDTH_THRESHOLD: f32 = 536.0;
const PARAMETER_TYPE_HP: i32 = 10;

struct Handles {
    hp_field: Ptr,
    max_hp_field: Ptr,
    hp_gauge_field: Option<Ptr>,
    default_sorting_order_field: Option<Ptr>,
    header_get_hp_gauge: Option<Ptr>,
    inc_dec_value_field: Option<Ptr>,
    inc_dec_bonus_field: Option<Ptr>,
    obscured_int_decrypt: Option<Ptr>,
}

unsafe impl Send for Handles {}
unsafe impl Sync for Handles {}

static HANDLES: OnceLock<Handles> = OnceLock::new();

#[repr(C)]
#[derive(Clone, Copy)]
struct RawObscuredInt {
    current_crypto_key: i32,
    hidden_value: i32,
    inited: u8,
    _pad1: [u8; 3],
    fake_value: i32,
    fake_value_active: u8,
    _pad2: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct DictEntryI32Ptr {
    hash_code: i32,
    next: i32,
    key: i32,
    _pad: i32,
    value: Ptr,
}

type NoArgFn = unsafe extern "C" fn(this: Ptr);
type SetupTwoFn = unsafe extern "C" fn(this: Ptr, hp: i32, max_hp: i32);
type PlayMaxValueFn = unsafe extern "C" fn(this: Ptr, value: i32, play_anime: u8);
type SetIntFn = unsafe extern "C" fn(this: Ptr, value: i32);
type PlayTrainingExecFn = unsafe extern "C" fn(this: Ptr, main: i32, pre: i32);
type PlayValueFiveFn =
    unsafe extern "C" fn(this: Ptr, main: i32, pre: i32, heal: i32, add_heal: i32, add_cost: i32);
type PreviewValueFn = unsafe extern "C" fn(this: Ptr, before_hp: i32, after_hp: i32);
type UpdateHpGaugeFn = unsafe extern "C" fn(this: Ptr, inc_dec_dic: Ptr);
type GetPtrMethodFn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> Ptr;
type ObscuredDecryptFn = unsafe extern "C" fn(value: i32, key: i32, mi: Ptr) -> i32;

thread_local! {
    static IN_UPDATE_HP_GAUGE: Cell<u32> = const { Cell::new(0) };
}

struct UpdateGuard;

impl UpdateGuard {
    fn enter() -> Self {
        IN_UPDATE_HP_GAUGE.with(|c| c.set(c.get().saturating_add(1)));
        Self
    }
}

impl Drop for UpdateGuard {
    fn drop(&mut self) {
        IN_UPDATE_HP_GAUGE.with(|c| c.set(c.get().saturating_sub(1)));
    }
}

fn inside_update_hp_gauge() -> bool {
    IN_UPDATE_HP_GAUGE.with(|c| c.get() > 0)
}

fn preview_deltas() -> &'static Mutex<HashMap<usize, i32>> {
    static MAP: OnceLock<Mutex<HashMap<usize, i32>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_preview_delta(gauge: Ptr, delta: Option<i32>) {
    if gauge.is_null() {
        return;
    }
    let key = gauge as usize;
    let mut map = preview_deltas().lock().unwrap();
    match delta.filter(|&d| d != 0) {
        Some(d) => {
            map.insert(key, d);
        }
        None => {
            map.remove(&key);
        }
    }
}

fn get_preview_delta(gauge: Ptr) -> Option<i32> {
    if gauge.is_null() {
        return None;
    }
    preview_deltas()
        .lock()
        .unwrap()
        .get(&(gauge as usize))
        .copied()
}

fn clear_preview_delta(gauge: Ptr) {
    if gauge.is_null() {
        return;
    }
    preview_deltas().lock().unwrap().remove(&(gauge as usize));
}

pub fn format_energy(hp: i32, max_hp: i32) -> String {
    format!("{hp} / {max_hp}")
}

pub fn format_energy_with_delta(hp: i32, max_hp: i32, delta: Option<i32>) -> String {
    match delta {
        Some(d) if d > 0 => format!("{hp} / {max_hp} <color=#7DFF8E>(+{d})</color>"),
        Some(d) if d < 0 => format!("{hp} / {max_hp} <color=#FF7878>({d})</color>"),
        _ => format_energy(hp, max_hp),
    }
}

pub fn preview_delta_from_play_value_5(
    main: i32,
    pre: i32,
    heal: i32,
    add_heal: i32,
    add_cost: i32,
) -> Option<i32> {
    if (pre == 0 || pre == main) && heal == 0 && add_heal == 0 && add_cost == 0 {
        return None;
    }
    if heal > main || add_heal > main {
        let d = heal.max(add_heal) - main;
        return (d > 0).then_some(d);
    }
    if pre > main || add_cost > main {
        let d = main - pre.max(add_cost);
        return (d < 0).then_some(d);
    }
    None
}

/// Center the label horizontally and vertically inside the inner 7-color rainbow bar,
/// automatically tracking right-edge growth as max energy increases above 100.
pub fn energy_label_position(
    bounds: Option<LocalBounds>,
    max_hp: i32,
    offset_x: f32,
    offset_y: f32,
) -> [f32; 2] {
    let extra_w = (max_hp.clamp(100, 120) - 100) as f32 * EXTRA_WIDTH_PER_HP;
    let expected_w = BASE_OUTER_WIDTH + extra_w;

    let usable = bounds.filter(|b| {
        let w = b.width();
        w >= MIN_VALID_OUTER_WIDTH && w <= expected_w + MAX_WIDTH_OVERFLOW_TOLERANCE
    });

    match usable {
        Some(b) => {
            // During the opening frame of PlayMaxValue(new_max, true), the Flash gauge has
            // not widened yet; project the target right edge so the label centers immediately.
            let effective_max_x = if b.width() <= UNSTRETCHED_WIDTH_THRESHOLD && max_hp >= 104 {
                b.min_x + expected_w
            } else {
                b.max_x
            };
            let inner_left = b.min_x + ENERGY_HEAD_LEFT;
            let inner_right = effective_max_x - GAUGE_CAP_RIGHT;
            let x = (inner_left + inner_right) * 0.5;
            let y = b.center_y() + INNER_BAR_Y_BIAS;
            [x + offset_x, y + offset_y]
        }
        None => {
            let inner_left = DEFAULT_BAR_MIN_X + ENERGY_HEAD_LEFT;
            let inner_right = DEFAULT_BAR_MIN_X + expected_w - GAUGE_CAP_RIGHT;
            let x = (inner_left + inner_right) * 0.5;
            let y = DEFAULT_BAR_CENTER_Y + INNER_BAR_Y_BIAS;
            [x + offset_x, y + offset_y]
        }
    }
}

fn resolved(value: Option<Ptr>, kind: &str, name: &str) -> Option<Ptr> {
    match value {
        Some(addr) => {
            api::log_debug(&format!("energy resolved {kind}: {name} @ {addr:p}"));
            Some(addr)
        }
        None => {
            api::log_warn(&format!(
                "energy lookup failed: {kind} {name}; career energy hook inactive"
            ));
            None
        }
    }
}

fn resolved_opt(value: Option<Ptr>, kind: &str, name: &str) -> Option<Ptr> {
    match value {
        Some(addr) => {
            api::log_debug(&format!("energy resolved {kind}: {name} @ {addr:p}"));
            Some(addr)
        }
        None => {
            api::log_warn(&format!("energy optional lookup failed: {kind} {name}"));
            None
        }
    }
}

pub fn install() -> bool {
    let r = il2cpp::resolver();

    let Some(hp_gauge_cls) = resolved(
        il2cpp::class_in(r, &UMA_IMAGES, NS, "SingleModeMainViewHpGauge"),
        "class",
        "Gallop.SingleModeMainViewHpGauge",
    ) else {
        return false;
    };

    let Some(hp_field) = resolved(
        r.field_of(hp_gauge_cls, "_hp"),
        "field",
        "SingleModeMainViewHpGauge._hp",
    ) else {
        return false;
    };
    let Some(max_hp_field) = resolved(
        r.field_of(hp_gauge_cls, "_maxHp"),
        "field",
        "SingleModeMainViewHpGauge._maxHp",
    ) else {
        return false;
    };
    let hp_gauge_field = r.field_of(hp_gauge_cls, "_hpGauge");
    let default_sorting_order_field = r.field_of(hp_gauge_cls, "_defaultHpGaugeSortingOrder");

    let Some(setup_0_addr) = resolved(
        r.method(hp_gauge_cls, "Setup", 0),
        "method",
        "SingleModeMainViewHpGauge.Setup(0)",
    ) else {
        return false;
    };
    let Some(setup_2_addr) = resolved(
        r.method(hp_gauge_cls, "Setup", 2),
        "method",
        "SingleModeMainViewHpGauge.Setup(2)",
    ) else {
        return false;
    };
    let Some(play_max_addr) = resolved(
        r.method(hp_gauge_cls, "PlayMaxValue", 2),
        "method",
        "SingleModeMainViewHpGauge.PlayMaxValue(2)",
    ) else {
        return false;
    };
    let Some(set_value_addr) = resolved(
        r.method(hp_gauge_cls, "SetValue", 1),
        "method",
        "SingleModeMainViewHpGauge.SetValue(1)",
    ) else {
        return false;
    };
    let Some(play_value_addr) = resolved(
        r.method(hp_gauge_cls, "PlayValue", 1),
        "method",
        "SingleModeMainViewHpGauge.PlayValue(1)",
    ) else {
        return false;
    };
    let Some(play_exec_addr) = resolved(
        r.method(hp_gauge_cls, "PlayValueOnTrainingExec", 2),
        "method",
        "SingleModeMainViewHpGauge.PlayValueOnTrainingExec(2)",
    ) else {
        return false;
    };
    let Some(play_in_addr) = resolved(
        r.method(hp_gauge_cls, "PlayIn", 0),
        "method",
        "SingleModeMainViewHpGauge.PlayIn(0)",
    ) else {
        return false;
    };
    let Some(play_in_end_addr) = resolved(
        r.method(hp_gauge_cls, "PlayInEnd", 0),
        "method",
        "SingleModeMainViewHpGauge.PlayInEnd(0)",
    ) else {
        return false;
    };
    let Some(play_out_addr) = resolved(
        r.method(hp_gauge_cls, "PlayOut", 0),
        "method",
        "SingleModeMainViewHpGauge.PlayOut(0)",
    ) else {
        return false;
    };

    // Optional preview & sorting symbols (non-fatal if absent in a future update).
    let header_ctrl_cls = resolved_opt(
        il2cpp::class_in(
            r,
            &UMA_IMAGES,
            NS,
            "SingleModeMainHeaderAndFooterController",
        ),
        "class",
        "Gallop.SingleModeMainHeaderAndFooterController",
    );
    let update_hp_gauge_addr = header_ctrl_cls.and_then(|c| {
        resolved_opt(
            r.method(c, "UpdateHpGauge", 1),
            "method",
            "SingleModeMainHeaderAndFooterController.UpdateHpGauge(1)",
        )
    });
    let header_get_hp_gauge = header_ctrl_cls.and_then(|c| {
        resolved_opt(
            r.method(c, "get_HpGauge", 0),
            "method",
            "SingleModeMainHeaderAndFooterController.get_HpGauge(0)",
        )
    });

    let inc_dec_cls = il2cpp::class_in(r, &UMA_IMAGES, NS, "WorkSingleModeData")
        .and_then(|w| r.nested(w, "ParamsIncDecInfo"));
    let inc_dec_value_field = inc_dec_cls
        .and_then(|c| resolved_opt(r.field_of(c, "Value"), "field", "ParamsIncDecInfo.Value"));
    let inc_dec_bonus_field = inc_dec_cls.and_then(|c| {
        resolved_opt(
            r.field_of(c, "BonusValue"),
            "field",
            "ParamsIncDecInfo.BonusValue",
        )
    });
    let obscured_int_decrypt = il2cpp::class_in(
        r,
        &PLUGINS_IMAGES,
        "CodeStage.AntiCheat.ObscuredTypes",
        "ObscuredInt",
    )
    .and_then(|c| {
        resolved_opt(
            r.method(c, "Decrypt", 2),
            "method",
            "ObscuredInt.Decrypt(2)",
        )
    });

    let play_value_5_addr = resolved_opt(
        r.method(hp_gauge_cls, "PlayValue", 5),
        "method",
        "SingleModeMainViewHpGauge.PlayValue(5)",
    );
    let preview_value_addr = resolved_opt(
        r.method(hp_gauge_cls, "PreviewValue", 2),
        "method",
        "SingleModeMainViewHpGauge.PreviewValue(2)",
    );
    let set_sorting_order_addr = resolved_opt(
        r.method(hp_gauge_cls, "SetSortingOrder", 1),
        "method",
        "SingleModeMainViewHpGauge.SetSortingOrder(1)",
    );
    let reset_sorting_order_addr = resolved_opt(
        r.method(hp_gauge_cls, "ResetSortingOrder", 0),
        "method",
        "SingleModeMainViewHpGauge.ResetSortingOrder(0)",
    );

    let _ = HANDLES.set(Handles {
        hp_field,
        max_hp_field,
        hp_gauge_field,
        default_sorting_order_field,
        header_get_hp_gauge,
        inc_dec_value_field,
        inc_dec_bonus_field,
        obscured_int_decrypt,
    });

    let required_ok = il2cpp::install_hook(
        setup_0_addr,
        hook_setup_0 as *mut c_void,
        "SingleModeMainViewHpGauge.Setup(0)",
    ) && il2cpp::install_hook(
        setup_2_addr,
        hook_setup_2 as *mut c_void,
        "SingleModeMainViewHpGauge.Setup(2)",
    ) && il2cpp::install_hook(
        play_max_addr,
        hook_play_max_value as *mut c_void,
        "SingleModeMainViewHpGauge.PlayMaxValue(2)",
    ) && il2cpp::install_hook(
        set_value_addr,
        hook_set_value as *mut c_void,
        "SingleModeMainViewHpGauge.SetValue(1)",
    ) && il2cpp::install_hook(
        play_value_addr,
        hook_play_value as *mut c_void,
        "SingleModeMainViewHpGauge.PlayValue(1)",
    ) && il2cpp::install_hook(
        play_exec_addr,
        hook_play_value_on_training_exec as *mut c_void,
        "SingleModeMainViewHpGauge.PlayValueOnTrainingExec(2)",
    ) && il2cpp::install_hook(
        play_in_addr,
        hook_play_in as *mut c_void,
        "SingleModeMainViewHpGauge.PlayIn(0)",
    ) && il2cpp::install_hook(
        play_in_end_addr,
        hook_play_in_end as *mut c_void,
        "SingleModeMainViewHpGauge.PlayInEnd(0)",
    ) && il2cpp::install_hook(
        play_out_addr,
        hook_play_out as *mut c_void,
        "SingleModeMainViewHpGauge.PlayOut(0)",
    );

    if !required_ok {
        return false;
    }

    if let Some(addr) = update_hp_gauge_addr {
        let _ = il2cpp::install_hook(
            addr,
            hook_update_hp_gauge as *mut c_void,
            "SingleModeMainHeaderAndFooterController.UpdateHpGauge(1)",
        );
    }
    if let Some(addr) = play_value_5_addr {
        let _ = il2cpp::install_hook(
            addr,
            hook_play_value_5 as *mut c_void,
            "SingleModeMainViewHpGauge.PlayValue(5)",
        );
    }
    if let Some(addr) = preview_value_addr {
        let _ = il2cpp::install_hook(
            addr,
            hook_preview_value as *mut c_void,
            "SingleModeMainViewHpGauge.PreviewValue(2)",
        );
    }
    if let Some(addr) = set_sorting_order_addr {
        let _ = il2cpp::install_hook(
            addr,
            hook_set_sorting_order as *mut c_void,
            "SingleModeMainViewHpGauge.SetSortingOrder(1)",
        );
    }
    if let Some(addr) = reset_sorting_order_addr {
        let _ = il2cpp::install_hook(
            addr,
            hook_reset_sorting_order as *mut c_void,
            "SingleModeMainViewHpGauge.ResetSortingOrder(0)",
        );
    }

    true
}

unsafe fn decrypt_obscured_int(raw: RawObscuredInt, decrypt_fn: Option<Ptr>) -> i32 {
    if raw.inited == 0 {
        return 0;
    }
    if let Some(f) = decrypt_fn {
        let func: ObscuredDecryptFn = std::mem::transmute(f);
        func(
            raw.hidden_value,
            raw.current_crypto_key,
            std::ptr::null_mut(),
        )
    } else {
        raw.hidden_value ^ raw.current_crypto_key
    }
}

unsafe fn extract_hp_delta(inc_dec_dic: Ptr) -> Option<i32> {
    if inc_dec_dic.is_null() {
        return None;
    }
    let h = HANDLES.get()?;
    let value_field = h.inc_dec_value_field?;
    let bonus_field = h.inc_dec_bonus_field?;

    let r = il2cpp::resolver();
    let dict_cls = il2cpp::object_class(inc_dec_dic);
    let entries_field = r.field_of(dict_cls, "_entries")?;
    let count_field = r.field_of(dict_cls, "_count")?;
    let entries_arr: Ptr = il2cpp::read_field(r, inc_dec_dic, entries_field);
    let count: i32 = il2cpp::read_field(r, inc_dec_dic, count_field);
    if entries_arr.is_null() || count <= 0 {
        return None;
    }

    let len = (count as usize).min(il2cpp::array_len(entries_arr)).min(64);
    let data = il2cpp::array_data(entries_arr) as *const DictEntryI32Ptr;
    let cfg = config::snapshot();

    for i in 0..len {
        let entry = data.add(i).read_unaligned();
        if entry.hash_code >= 0 && entry.key == PARAMETER_TYPE_HP && !entry.value.is_null() {
            let val_raw: RawObscuredInt = il2cpp::read_field(r, entry.value, value_field);
            let bonus_raw: RawObscuredInt = il2cpp::read_field(r, entry.value, bonus_field);
            let val = decrypt_obscured_int(val_raw, h.obscured_int_decrypt);
            let bonus = decrypt_obscured_int(bonus_raw, h.obscured_int_decrypt);
            let total = val.saturating_add(bonus);
            if cfg.debug_log {
                api::log_debug(&format!(
                    "energy: Hp ParamsIncDecInfo val={val} bonus={bonus} total={total}"
                ));
            }
            return (total != 0).then_some(total);
        }
    }
    None
}

unsafe fn refresh_energy_label(this: Ptr) {
    let cfg = config::snapshot();
    if !cfg.enabled || !cfg.show_energy {
        ui_text::hide_label(this, CHILD_NAME);
        return;
    }
    if this.is_null() {
        return;
    }
    let Some(h) = HANDLES.get() else { return };
    let r = il2cpp::resolver();
    let hp: i32 = il2cpp::read_field(r, this, h.hp_field);
    let max_hp: i32 = il2cpp::read_field(r, this, h.max_hp_field);
    if max_hp <= 0 {
        ui_text::hide_label(this, CHILD_NAME);
        return;
    }

    let ref_tf = ui_text::component_transform(this);
    let gauge_root = h
        .hp_gauge_field
        .map(|f| il2cpp::read_field::<_, Ptr>(r, this, f))
        .filter(|p| !p.is_null())
        .unwrap_or(this);
    let bounds = ui_text::measure_local_bounds(gauge_root, ref_tf);

    let pos = energy_label_position(bounds, max_hp, cfg.energy_offset_x, cfg.energy_offset_y);
    let delta = get_preview_delta(this);
    let text = format_energy_with_delta(hp, max_hp, delta);

    let spec = LabelSpec {
        child_name: CHILD_NAME,
        text: &text,
        font_size: config::clamp_font_size(cfg.energy_font_size),
        color: [1.0, 1.0, 1.0, 1.0],
        outline_color: [0.12, 0.09, 0.08, 0.98],
        outline_distance: [2.0, -2.0],
        shadow_color: Some([0.0, 0.0, 0.0, 0.55]),
        alignment: TEXT_ANCHOR_MIDDLE_CENTER,
        pivot: [0.5, 0.5],
        anchored_position: pos,
        size_delta: [360.0, 44.0],
        bold: true,
        rich_text: true,
    };
    ui_text::upsert_label(this, &spec);

    let sorting = ui_text::measure_renderer_sorting(gauge_root);
    let (layer_id, order) = match sorting {
        Some((lid, ord)) => (Some(lid), ord.saturating_add(2)),
        None => {
            let fallback_ord = h
                .default_sorting_order_field
                .map(|f| il2cpp::read_field::<_, i32>(r, this, f))
                .filter(|&o| o > 0)
                .unwrap_or(500);
            (None, fallback_ord.saturating_add(2))
        }
    };
    ui_text::set_label_sorting(this, CHILD_NAME, layer_id, order);

    if cfg.debug_log {
        api::log_debug(&format!(
            "energy: {hp}/{max_hp} delta={delta:?} bounds={bounds:?} pos={pos:?} sorting={sorting:?}"
        ));
    }
}

unsafe extern "C" fn hook_setup_0(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_setup_0 as *mut c_void,
            "SingleModeMainViewHpGauge.Setup(0)",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }
        clear_preview_delta(this);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_setup_2(this: Ptr, hp: i32, max_hp: i32) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_setup_2 as *mut c_void,
            "SingleModeMainViewHpGauge.Setup(2)",
        ) {
            let orig: SetupTwoFn = std::mem::transmute(t);
            orig(this, hp, max_hp);
        }
        clear_preview_delta(this);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_play_max_value(this: Ptr, value: i32, play_anime: u8) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_max_value as *mut c_void,
            "SingleModeMainViewHpGauge.PlayMaxValue(2)",
        ) {
            let orig: PlayMaxValueFn = std::mem::transmute(t);
            orig(this, value, play_anime);
        }
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_set_value(this: Ptr, value: i32) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_set_value as *mut c_void,
            "SingleModeMainViewHpGauge.SetValue(1)",
        ) {
            let orig: SetIntFn = std::mem::transmute(t);
            orig(this, value);
        }
        clear_preview_delta(this);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_play_value(this: Ptr, value: i32) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_value as *mut c_void,
            "SingleModeMainViewHpGauge.PlayValue(1)",
        ) {
            let orig: SetIntFn = std::mem::transmute(t);
            orig(this, value);
        }
        clear_preview_delta(this);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_play_value_on_training_exec(this: Ptr, main: i32, pre: i32) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_value_on_training_exec as *mut c_void,
            "SingleModeMainViewHpGauge.PlayValueOnTrainingExec(2)",
        ) {
            let orig: PlayTrainingExecFn = std::mem::transmute(t);
            orig(this, main, pre);
        }
        clear_preview_delta(this);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_play_in(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_in as *mut c_void,
            "SingleModeMainViewHpGauge.PlayIn(0)",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_play_in_end(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_in_end as *mut c_void,
            "SingleModeMainViewHpGauge.PlayInEnd(0)",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_play_out(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_out as *mut c_void,
            "SingleModeMainViewHpGauge.PlayOut(0)",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }
        clear_preview_delta(this);
        ui_text::hide_label(this, CHILD_NAME);
    });
}

unsafe extern "C" fn hook_update_hp_gauge(this: Ptr, inc_dec_dic: Ptr) {
    let _ = catch_unwind(|| unsafe {
        let _guard = UpdateGuard::enter();
        if let Some(t) = il2cpp::trampoline(
            hook_update_hp_gauge as *mut c_void,
            "SingleModeMainHeaderAndFooterController.UpdateHpGauge(1)",
        ) {
            let orig: UpdateHpGaugeFn = std::mem::transmute(t);
            orig(this, inc_dec_dic);
        }

        let Some(h) = HANDLES.get() else { return };
        let Some(get_gauge_addr) = h.header_get_hp_gauge else {
            return;
        };
        if this.is_null() {
            return;
        }
        let get_gauge: GetPtrMethodFn = std::mem::transmute(get_gauge_addr);
        let gauge = get_gauge(this, std::ptr::null_mut());
        if gauge.is_null() {
            return;
        }
        let delta = extract_hp_delta(inc_dec_dic);
        set_preview_delta(gauge, delta);
        refresh_energy_label(gauge);
    });
}

unsafe extern "C" fn hook_play_value_5(
    this: Ptr,
    main: i32,
    pre: i32,
    heal: i32,
    add_heal: i32,
    add_cost: i32,
) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_value_5 as *mut c_void,
            "SingleModeMainViewHpGauge.PlayValue(5)",
        ) {
            let orig: PlayValueFiveFn = std::mem::transmute(t);
            orig(this, main, pre, heal, add_heal, add_cost);
        }
        if inside_update_hp_gauge() {
            return;
        }
        let delta = preview_delta_from_play_value_5(main, pre, heal, add_heal, add_cost);
        if config::snapshot().debug_log {
            api::log_debug(&format!(
                "energy: PlayValue(5) main={main} pre={pre} heal={heal} add_heal={add_heal} add_cost={add_cost} -> delta={delta:?}"
            ));
        }
        set_preview_delta(this, delta);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_preview_value(this: Ptr, before_hp: i32, after_hp: i32) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_preview_value as *mut c_void,
            "SingleModeMainViewHpGauge.PreviewValue(2)",
        ) {
            let orig: PreviewValueFn = std::mem::transmute(t);
            orig(this, before_hp, after_hp);
        }
        let diff = after_hp.saturating_sub(before_hp);
        let delta = (diff != 0).then_some(diff);
        if config::snapshot().debug_log {
            api::log_debug(&format!(
                "energy: PreviewValue({before_hp}, {after_hp}) -> delta={delta:?}"
            ));
        }
        set_preview_delta(this, delta);
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_set_sorting_order(this: Ptr, sorting_order: i32) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_set_sorting_order as *mut c_void,
            "SingleModeMainViewHpGauge.SetSortingOrder(1)",
        ) {
            let orig: SetIntFn = std::mem::transmute(t);
            orig(this, sorting_order);
        }
        refresh_energy_label(this);
    });
}

unsafe extern "C" fn hook_reset_sorting_order(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_reset_sorting_order as *mut c_void,
            "SingleModeMainViewHpGauge.ResetSortingOrder(0)",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }
        refresh_energy_label(this);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: [f32; 2], b: [f32; 2]) {
        assert!(
            (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01,
            "expected {b:?}, got {a:?}"
        );
    }

    #[test]
    fn formats_current_over_max_energy() {
        assert_eq!(format_energy(74, 100), "74 / 100");
        assert_eq!(format_energy(0, 120), "0 / 120");
        assert_eq!(format_energy_with_delta(100, 100, None), "100 / 100");
        assert_eq!(format_energy_with_delta(100, 100, Some(0)), "100 / 100");
        assert_eq!(
            format_energy_with_delta(80, 100, Some(5)),
            "80 / 100 <color=#7DFF8E>(+5)</color>"
        );
        assert_eq!(
            format_energy_with_delta(100, 100, Some(-21)),
            "100 / 100 <color=#FF7878>(-21)</color>"
        );
    }

    #[test]
    fn energy_position_centers_inside_inner_rainbow_bar_at_100() {
        let bounds = LocalBounds {
            min_x: -313.7,
            max_x: 219.3,
            min_y: -37.6,
            max_y: 33.4,
        };
        approx_eq(
            energy_label_position(Some(bounds), 100, 0.0, 0.0),
            [1.3, -0.1],
        );
        approx_eq(
            energy_label_position(Some(bounds), 100, -4.0, 3.0),
            [-2.7, 2.9],
        );
    }

    #[test]
    fn energy_position_auto_centers_when_max_hp_increases() {
        let settled_120 = LocalBounds {
            min_x: -313.7,
            max_x: 308.3,
            min_y: -37.6,
            max_y: 33.4,
        };
        approx_eq(
            energy_label_position(Some(settled_120), 120, 0.0, 0.0),
            [45.8, -0.1],
        );

        let pre_stretch_120 = LocalBounds {
            min_x: -313.7,
            max_x: 219.3,
            min_y: -37.6,
            max_y: 33.4,
        };
        approx_eq(
            energy_label_position(Some(pre_stretch_120), 120, 0.0, 0.0),
            [45.8, -0.1],
        );

        let settled_108 = LocalBounds {
            min_x: -313.7,
            max_x: 254.9,
            min_y: -37.6,
            max_y: 33.4,
        };
        approx_eq(
            energy_label_position(Some(settled_108), 108, 0.0, 0.0),
            [19.1, -0.1],
        );
    }

    #[test]
    fn energy_position_rejects_particle_inflated_bounds_and_fallback() {
        let glow_bounds = LocalBounds {
            min_x: -584.8,
            max_x: 269.2,
            min_y: -37.6,
            max_y: 33.4,
        };
        approx_eq(
            energy_label_position(Some(glow_bounds), 100, 0.0, 0.0),
            [1.3, -0.1],
        );
        approx_eq(energy_label_position(None, 100, 0.0, 0.0), [1.3, -0.1]);
        approx_eq(energy_label_position(None, 120, 0.0, 0.0), [45.8, -0.1]);
        approx_eq(energy_label_position(None, 150, 5.0, -4.0), [50.8, -4.1]);
    }

    #[test]
    fn preview_delta_from_play_value_5_cases() {
        assert_eq!(preview_delta_from_play_value_5(79, 100, 0, 0, 0), Some(-21));
        assert_eq!(
            preview_delta_from_play_value_5(75, 100, 0, 0, 95),
            Some(-25)
        );
        assert_eq!(preview_delta_from_play_value_5(80, 0, 85, 0, 0), Some(5));
        assert_eq!(preview_delta_from_play_value_5(80, 0, 85, 90, 0), Some(10));
        assert_eq!(preview_delta_from_play_value_5(100, 0, 0, 0, 0), None);
        assert_eq!(preview_delta_from_play_value_5(80, 80, 0, 0, 0), None);
    }

    #[test]
    fn abi_struct_sizes() {
        assert_eq!(std::mem::size_of::<RawObscuredInt>(), 20);
        assert_eq!(std::mem::size_of::<DictEntryI32Ptr>(), 24);
    }
}
