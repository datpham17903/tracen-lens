//! Display exact numeric Parent Affinity next to the △/○/◎ icon and on Affinity-sorted cards.

use crate::api;
use crate::config;
use crate::il2cpp::{self, Ptr};
use crate::ui_text::{self, LabelSpec, LocalBounds, TEXT_ANCHOR_MIDDLE_LEFT};
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::catch_unwind;
use std::sync::{Mutex, OnceLock};

const UMA_IMAGES: [&str; 2] = ["umamusume", "umamusume.dll"];
const NS: &str = "Gallop";
const CHILD_NAME: &str = "TracenLens_AffinityLabel";
const HEADER_SHIFT_X: f32 = -44.0;

struct Handles {
    entry_info_field: Ptr,
    flash_field: Option<Ptr>,
    first_chara_field: Ptr,
    second_chara_field: Ptr,
    get_chara_id_addr: Ptr,
    calc_relation_point_addr: Ptr,
}

struct CardHandles {
    rank_score_text_field: Ptr,
    get_text_addr: Ptr,
    set_text_addr: Ptr,
}

unsafe impl Send for Handles {}
unsafe impl Sync for Handles {}
unsafe impl Send for CardHandles {}
unsafe impl Sync for CardHandles {}

static HANDLES: OnceLock<Handles> = OnceLock::new();
static CARD_HANDLES: OnceLock<CardHandles> = OnceLock::new();
static SHIFTED_INSTANCES: OnceLock<Mutex<HashMap<usize, f32>>> = OnceLock::new();

fn shifted_instances() -> &'static Mutex<HashMap<usize, f32>> {
    SHIFTED_INSTANCES.get_or_init(|| Mutex::new(HashMap::new()))
}

unsafe fn ensure_shifted(this: Ptr, parent_rect: Option<[f32; 4]>) {
    if this.is_null() || !parent_rect.is_some_and(|r| r[2] >= 110.0) {
        return;
    }
    let key = this as usize;
    let Ok(mut map) = shifted_instances().lock() else {
        return;
    };
    if !map.contains_key(&key) && ui_text::shift_component_anchored_x(this, HEADER_SHIFT_X) {
        map.insert(key, HEADER_SHIFT_X);
    }
}

unsafe fn restore_shift(this: Ptr) {
    if this.is_null() {
        return;
    }
    let key = this as usize;
    let Ok(mut map) = shifted_instances().lock() else {
        return;
    };
    if let Some(delta) = map.remove(&key) {
        ui_text::shift_component_anchored_x(this, -delta);
    }
}

type InitializeFn = unsafe extern "C" fn(this: Ptr, entry_info: Ptr);
type PlayChangeAnimFn = unsafe extern "C" fn(this: Ptr, chara1: Ptr, chara2: Ptr);
type NoArgFn = unsafe extern "C" fn(this: Ptr);
type SetupRelationRankFn =
    unsafe extern "C" fn(this: Ptr, relation_point: i32, force_rank_none: u8);

type GetCharaIdFn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> i32;
type CalcRelationPointFn =
    unsafe extern "C" fn(base_chara_id: i32, chara1: Ptr, chara2: Ptr, mi: Ptr) -> i32;
type GetTextFn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> Ptr;
type SetTextFn = unsafe extern "C" fn(this: Ptr, text: Ptr, mi: Ptr);

pub fn format_affinity(points: i32) -> String {
    points.to_string()
}

/// Place the affinity number immediately to the right of the △/○/◎ icon.
/// Uses `b.center_x() + 26.0` instead of `b.max_x` so burst-animation bounds
/// expansion does not bounce the number sideways, and falls back to `parent_rect`'s
/// right edge before Flash bounds become valid so there is zero first-frame jump.
pub fn affinity_label_position(
    bounds: Option<LocalBounds>,
    parent_rect: Option<[f32; 4]>,
    offset_x: f32,
    offset_y: f32,
) -> [f32; 2] {
    match bounds {
        Some(b) => [b.center_x() + 26.0 + offset_x, b.center_y() + offset_y],
        None => match parent_rect {
            Some(r) => [r[0] + r[2] - 24.0 + offset_x, r[1] + r[3] * 0.5 + offset_y],
            None => [30.0 + offset_x, offset_y],
        },
    }
}

/// Append numeric affinity onto card sort text (e.g. `"Affinity: ◎"` -> `"Affinity: ◎ 156"`),
/// stripping any previously appended score so repeated binds stay idempotent.
pub fn append_card_affinity(current: &str, relation_point: i32) -> String {
    let trimmed = current.trim_end();
    let base = strip_trailing_affinity(trimmed);
    if base.is_empty() {
        relation_point.to_string()
    } else {
        format!("{base} {relation_point}")
    }
}

fn strip_trailing_affinity(s: &str) -> &str {
    // Strip trailing ` (123)` if present.
    if let Some(without_paren) = s.strip_suffix(')') {
        if let Some(open) = without_paren.rfind(" (") {
            let digits = &without_paren[open + 2..];
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
                return without_paren[..open].trim_end();
            }
        }
    }
    // Strip trailing ` 123` if present.
    if let Some(space) = s.rfind(' ') {
        let digits = &s[space + 1..];
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            return s[..space].trim_end();
        }
    }
    s
}

fn resolved(value: Option<Ptr>, kind: &str, name: &str) -> Option<Ptr> {
    match value {
        Some(addr) => {
            api::log_debug(&format!("affinity resolved {kind}: {name} @ {addr:p}"));
            Some(addr)
        }
        None => {
            api::log_warn(&format!(
                "affinity lookup failed: {kind} {name}; parent affinity hook inactive"
            ));
            None
        }
    }
}

pub fn install() -> bool {
    let r = il2cpp::resolver();

    let Some(matching_rank) = resolved(
        il2cpp::class_in(
            r,
            &UMA_IMAGES,
            NS,
            "PartsSingleModeStartSuccessionMatchingRank",
        ),
        "class",
        "Gallop.PartsSingleModeStartSuccessionMatchingRank",
    ) else {
        return false;
    };
    let Some(start_vc) = resolved(
        il2cpp::class_in(r, &UMA_IMAGES, NS, "SingleModeStartViewController"),
        "class",
        "Gallop.SingleModeStartViewController",
    ) else {
        return false;
    };
    let Some(entry_info_cls) = resolved(
        r.nested(start_vc, "EntryInfo"),
        "class",
        "Gallop.SingleModeStartViewController.EntryInfo",
    ) else {
        return false;
    };
    let Some(single_mode_utils) = resolved(
        il2cpp::class_in(r, &UMA_IMAGES, NS, "SingleModeUtils"),
        "class",
        "Gallop.SingleModeUtils",
    ) else {
        return false;
    };

    let Some(entry_info_field) = resolved(
        r.field_of(matching_rank, "_entryInfo"),
        "field",
        "PartsSingleModeStartSuccessionMatchingRank._entryInfo",
    ) else {
        return false;
    };
    let flash_field = r.field_of(matching_rank, "_flash");
    let Some(first_chara_field) = resolved(
        r.field_of(entry_info_cls, "SuccessionTrainedChara_First"),
        "field",
        "EntryInfo.SuccessionTrainedChara_First",
    ) else {
        return false;
    };
    let Some(second_chara_field) = resolved(
        r.field_of(entry_info_cls, "SuccessionTrainedChara_Second"),
        "field",
        "EntryInfo.SuccessionTrainedChara_Second",
    ) else {
        return false;
    };
    let Some(get_chara_id_addr) = resolved(
        r.method(entry_info_cls, "GetCharaId", 0),
        "method",
        "EntryInfo.GetCharaId(0)",
    ) else {
        return false;
    };
    let Some(calc_relation_point_addr) = resolved(
        r.method(single_mode_utils, "CalcRelationPoint", 3),
        "method",
        "SingleModeUtils.CalcRelationPoint(3)",
    ) else {
        return false;
    };

    let Some(init_addr) = resolved(
        r.method(matching_rank, "Initialize", 1),
        "method",
        "PartsSingleModeStartSuccessionMatchingRank.Initialize(1)",
    ) else {
        return false;
    };
    let Some(play_change_addr) = resolved(
        r.method(matching_rank, "PlayChangeAnimation", 2),
        "method",
        "PartsSingleModeStartSuccessionMatchingRank.PlayChangeAnimation(2)",
    ) else {
        return false;
    };
    let Some(apply_label_addr) = resolved(
        r.method(matching_rank, "ApplyLabel", 0),
        "method",
        "PartsSingleModeStartSuccessionMatchingRank.ApplyLabel(0)",
    ) else {
        return false;
    };
    let Some(release_addr) = resolved(
        r.method(matching_rank, "Release", 0),
        "method",
        "PartsSingleModeStartSuccessionMatchingRank.Release(0)",
    ) else {
        return false;
    };

    let _ = HANDLES.set(Handles {
        entry_info_field,
        flash_field,
        first_chara_field,
        second_chara_field,
        get_chara_id_addr,
        calc_relation_point_addr,
    });

    let ok = il2cpp::install_hook(
        init_addr,
        hook_initialize as *mut c_void,
        "PartsSingleModeStartSuccessionMatchingRank.Initialize",
    ) && il2cpp::install_hook(
        play_change_addr,
        hook_play_change_animation as *mut c_void,
        "PartsSingleModeStartSuccessionMatchingRank.PlayChangeAnimation(2)",
    ) && il2cpp::install_hook(
        apply_label_addr,
        hook_apply_label as *mut c_void,
        "PartsSingleModeStartSuccessionMatchingRank.ApplyLabel",
    ) && il2cpp::install_hook(
        release_addr,
        hook_release as *mut c_void,
        "PartsSingleModeStartSuccessionMatchingRank.Release",
    );

    // Optional: append numeric affinity on Affinity-sorted parent cards.
    install_card_hook();

    ok
}

fn install_card_hook() {
    let r = il2cpp::resolver();
    let Some(card_frame) = il2cpp::class_in(r, &UMA_IMAGES, NS, "PartsCharacterCardFrame") else {
        return;
    };
    let Some(text_common) = il2cpp::class_in(r, &UMA_IMAGES, NS, "TextCommon") else {
        return;
    };
    let Some(rank_score_text_field) = r.field_of(card_frame, "_sortTextRankScore") else {
        return;
    };
    let Some(get_text_addr) = r.method(text_common, "get_text", 0) else {
        return;
    };
    let Some(set_text_addr) = r.method(text_common, "set_text", 1) else {
        return;
    };
    let Some(setup_rank_addr) = r.method(card_frame, "SetupRelationRank", 2) else {
        return;
    };

    let _ = CARD_HANDLES.set(CardHandles {
        rank_score_text_field,
        get_text_addr,
        set_text_addr,
    });

    let _ = il2cpp::install_hook(
        setup_rank_addr,
        hook_setup_relation_rank as *mut c_void,
        "PartsCharacterCardFrame.SetupRelationRank",
    );
}

unsafe fn measure_matching_bounds(h: &Handles, this: Ptr) -> Option<LocalBounds> {
    let ref_tf = ui_text::component_transform(this);
    let flash_root = h
        .flash_field
        .map(|f| il2cpp::read_field::<_, Ptr>(il2cpp::resolver(), this, f))
        .filter(|p| !p.is_null())
        .unwrap_or(this);
    ui_text::measure_local_bounds(flash_root, ref_tf)
}

unsafe fn update_matching_rank(this: Ptr, entry_info: Ptr, chara1: Ptr, chara2: Ptr) {
    let cfg = config::snapshot();
    if !cfg.enabled || !cfg.show_affinity {
        ui_text::hide_label(this, CHILD_NAME);
        restore_shift(this);
        return;
    }
    if this.is_null() || entry_info.is_null() || (chara1.is_null() && chara2.is_null()) {
        ui_text::hide_label(this, CHILD_NAME);
        restore_shift(this);
        return;
    }
    let Some(h) = HANDLES.get() else { return };

    let get_chara_id: GetCharaIdFn = std::mem::transmute(h.get_chara_id_addr);
    let base_chara_id = get_chara_id(entry_info, std::ptr::null_mut());
    if base_chara_id <= 0 {
        ui_text::hide_label(this, CHILD_NAME);
        restore_shift(this);
        return;
    }

    let calc_point: CalcRelationPointFn = std::mem::transmute(h.calc_relation_point_addr);
    let points = calc_point(base_chara_id, chara1, chara2, std::ptr::null_mut());

    let parent_rect = ui_text::get_component_rect(this);
    ensure_shifted(this, parent_rect);

    let bounds = measure_matching_bounds(h, this);
    let pos = affinity_label_position(
        bounds,
        parent_rect,
        cfg.affinity_offset_x,
        cfg.affinity_offset_y,
    );
    let text = format_affinity(points);

    let spec = LabelSpec {
        child_name: CHILD_NAME,
        text: &text,
        font_size: config::clamp_font_size(cfg.affinity_font_size),
        color: [1.0, 0.43, 0.16, 1.0],
        outline_color: [1.0, 1.0, 1.0, 1.0],
        outline_distance: [2.4, -2.4],
        shadow_color: Some([0.55, 0.18, 0.05, 0.65]),
        alignment: TEXT_ANCHOR_MIDDLE_LEFT,
        pivot: [0.0, 0.5],
        anchored_position: pos,
        size_delta: [140.0, 56.0],
        bold: true,
        rich_text: false,
    };
    ui_text::upsert_label(this, &spec);

    if cfg.debug_log {
        api::log_debug(&format!(
            "affinity: base={base_chara_id} points={points} parent_rect={parent_rect:?} bounds={bounds:?} pos={pos:?}"
        ));
    }
}

unsafe extern "C" fn hook_initialize(this: Ptr, entry_info: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_initialize as *mut c_void,
            "PartsSingleModeStartSuccessionMatchingRank.Initialize",
        ) {
            let orig: InitializeFn = std::mem::transmute(t);
            orig(this, entry_info);
        }

        let Some(h) = HANDLES.get() else { return };
        if entry_info.is_null() {
            ui_text::hide_label(this, CHILD_NAME);
            restore_shift(this);
            return;
        }
        let r = il2cpp::resolver();
        let chara1: Ptr = il2cpp::read_field(r, entry_info, h.first_chara_field);
        let chara2: Ptr = il2cpp::read_field(r, entry_info, h.second_chara_field);
        update_matching_rank(this, entry_info, chara1, chara2);
    });
}

unsafe extern "C" fn hook_play_change_animation(this: Ptr, chara1: Ptr, chara2: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_play_change_animation as *mut c_void,
            "PartsSingleModeStartSuccessionMatchingRank.PlayChangeAnimation(2)",
        ) {
            let orig: PlayChangeAnimFn = std::mem::transmute(t);
            orig(this, chara1, chara2);
        }

        let Some(h) = HANDLES.get() else { return };
        let entry_info: Ptr = il2cpp::read_field(il2cpp::resolver(), this, h.entry_info_field);
        update_matching_rank(this, entry_info, chara1, chara2);
    });
}

unsafe extern "C" fn hook_apply_label(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_apply_label as *mut c_void,
            "PartsSingleModeStartSuccessionMatchingRank.ApplyLabel",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }

        let cfg = config::snapshot();
        if !cfg.enabled || !cfg.show_affinity {
            return;
        }
        let Some(h) = HANDLES.get() else { return };
        // Never overwrite text from `_entryInfo` here: during parent preview in
        // SuccessionDetail, `_entryInfo` still holds the previously committed parents.
        if let Some(bounds) = measure_matching_bounds(h, this) {
            let parent_rect = ui_text::get_component_rect(this);
            let pos = affinity_label_position(
                Some(bounds),
                parent_rect,
                cfg.affinity_offset_x,
                cfg.affinity_offset_y,
            );
            ui_text::reposition_existing_label(this, CHILD_NAME, pos);
        }
    });
}

unsafe extern "C" fn hook_release(this: Ptr) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_release as *mut c_void,
            "PartsSingleModeStartSuccessionMatchingRank.Release",
        ) {
            let orig: NoArgFn = std::mem::transmute(t);
            orig(this);
        }

        ui_text::hide_label(this, CHILD_NAME);
        restore_shift(this);
    });
}

unsafe extern "C" fn hook_setup_relation_rank(this: Ptr, relation_point: i32, force_rank_none: u8) {
    let _ = catch_unwind(|| unsafe {
        if let Some(t) = il2cpp::trampoline(
            hook_setup_relation_rank as *mut c_void,
            "PartsCharacterCardFrame.SetupRelationRank",
        ) {
            let orig: SetupRelationRankFn = std::mem::transmute(t);
            orig(this, relation_point, force_rank_none);
        }

        let cfg = config::snapshot();
        if !cfg.enabled || !cfg.show_card_affinity || force_rank_none != 0 || relation_point < 0 {
            return;
        }
        let Some(ch) = CARD_HANDLES.get() else { return };
        let label: Ptr = il2cpp::read_field(il2cpp::resolver(), this, ch.rank_score_text_field);
        if label.is_null() {
            return;
        }
        let get_text: GetTextFn = std::mem::transmute(ch.get_text_addr);
        let current =
            il2cpp::read_string(get_text(label, std::ptr::null_mut())).unwrap_or_default();
        let updated = append_card_affinity(&current, relation_point);
        let text_obj = il2cpp::new_string(&updated);
        if !text_obj.is_null() {
            let set_text: SetTextFn = std::mem::transmute(ch.set_text_addr);
            set_text(label, text_obj, std::ptr::null_mut());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_affinity_points_as_integer() {
        assert_eq!(format_affinity(0), "0");
        assert_eq!(format_affinity(156), "156");
    }

    #[test]
    fn affinity_position_places_right_of_icon_bounds() {
        let bounds = LocalBounds {
            min_x: -40.0,
            max_x: 40.0,
            min_y: -30.0,
            max_y: 30.0,
        };
        assert_eq!(
            affinity_label_position(Some(bounds), None, 0.0, 0.0),
            [26.0, 0.0]
        );
        assert_eq!(
            affinity_label_position(Some(bounds), None, 6.0, -3.0),
            [32.0, -3.0]
        );
    }

    #[test]
    fn affinity_position_falls_back_cleanly_without_bounds() {
        assert_eq!(
            affinity_label_position(None, Some([-288.0, -86.4, 288.0, 86.4]), 0.0, 0.0),
            [-24.0, -43.2]
        );
        assert_eq!(affinity_label_position(None, None, 0.0, 0.0), [30.0, 0.0]);
        assert_eq!(affinity_label_position(None, None, -10.0, 5.0), [20.0, 5.0]);
    }

    #[test]
    fn appends_card_affinity_and_remains_idempotent() {
        assert_eq!(append_card_affinity("Affinity: ◎", 156), "Affinity: ◎ 156");
        assert_eq!(
            append_card_affinity("Affinity: ◎ 156", 172),
            "Affinity: ◎ 172"
        );
        assert_eq!(
            append_card_affinity("Affinity: 〇 (120)", 140),
            "Affinity: 〇 140"
        );
        assert_eq!(append_card_affinity("", 88), "88");
    }
}
