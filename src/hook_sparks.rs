//! Hooks for Compact Sparks UI:
//! - Scope 1: `Gallop.DialogSingleModeFactorList.Setup(3)`, `UpdateUI(2)`, `PlayInAnimation(1)` (2-parent Sparks List)
//! - Scope 2: `Gallop.PartsFactorTree.Setup(2)` (1-parent Sparks detail / tree view)

use crate::api;
use crate::config;
use crate::il2cpp::{self, HostIl2Cpp, Ptr, Resolver};
use crate::sparks_layout::{
    self, BoxVisualKind, ClickTarget, LayoutElement, LayoutPlan, ParentRawSparks, RawSpark,
    SparkCategory,
};
use crate::ui_text::{self, BoxSpec, FittedTextSpec};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};

const UMA_IMAGES: [&str; 2] = ["umamusume", "umamusume.dll"];
const UMA_NS: &str = "Gallop";

const LIST_CHILD_NAME: &str = "TracenLens_CompactSparksList";
const TREE_CHILD_NAME: &str = "TracenLens_CompactSparksTree";

type GetPtrFn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> Ptr;
type GetI32Fn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> i32;
type FactorNameFn = unsafe extern "C" fn(this: Ptr, lv: i32, mi: Ptr) -> Ptr;
type GetCharaNameFn = unsafe extern "C" fn(chara_id: i32, mi: Ptr) -> Ptr;

type DialogFactorSetupFn =
    unsafe extern "C" fn(this: Ptr, tc1: Ptr, tc2: Ptr, disp_stack: i32, mi: Ptr);
type DialogFactorUpdateFn = unsafe extern "C" fn(this: Ptr, tc1: Ptr, tc2: Ptr, mi: Ptr);
type DialogPlayInFn = unsafe extern "C" fn(this: Ptr, disp_stack: i32, mi: Ptr);
type PartsTreeSetupFn = unsafe extern "C" fn(this: Ptr, param: Ptr, hash: i32, mi: Ptr);

struct SparksHandles {
    sf_group_id_field: Ptr,
    sf_rarity_field: Ptr,
    sf_type_field: Ptr,
    sf_name_fn: Ptr,

    tc_get_name: Ptr,
    tc_get_gp1: Ptr,
    tc_get_gp2: Ptr,
    tc_get_factors: Ptr,

    sc_get_chara_id: Ptr,
    sc_get_factors: Ptr,

    get_chara_name_by_id: Ptr,

    dlg_tree1_field: Ptr,
    dlg_tree2_field: Ptr,
    dlg_scroll_rect_field: Ptr,
    dlg_content_root_field: Ptr,

    tree_parent_frame_field: Ptr,
    tree_gp1_frame_field: Ptr,
    tree_gp2_frame_field: Ptr,
    tree_empty_text_field: Ptr,
    tree_line_field: Ptr,
    tree_param_tc_field: Ptr,

    // Optional native sprite & click-event bindings
    content_type: Option<Ptr>,
    frame_content_list_field: Option<Ptr>,
    frame_chara_btn_field: Option<Ptr>,
    content_frame_img_field: Option<Ptr>,
    content_info_btn_field: Option<Ptr>,
    content_factor_field: Option<Ptr>,
    content_factor_name_field: Option<Ptr>,
    chara_btn_my_btn_field: Option<Ptr>,
}

unsafe impl Send for SparksHandles {}
unsafe impl Sync for SparksHandles {}

static HANDLES: OnceLock<SparksHandles> = OnceLock::new();
static CACHED_WHITE_SPRITE: AtomicUsize = AtomicUsize::new(0);
static LAST_DIALOG_CHARAS: OnceLock<Mutex<HashMap<usize, (usize, usize)>>> = OnceLock::new();

fn dialog_charas_map() -> &'static Mutex<HashMap<usize, (usize, usize)>> {
    LAST_DIALOG_CHARAS.get_or_init(|| Mutex::new(HashMap::new()))
}

#[derive(Default)]
struct InteractiveBindings {
    white_pill_sprite: Ptr,
    parent_clicks: [Ptr; 2],
    spark_clicks: HashMap<(usize, i32, SparkCategory), (i32, Ptr)>,
    spark_clicks_by_name: HashMap<(usize, String), Ptr>,
}

fn need(value: Option<Ptr>, what: &str) -> Option<Ptr> {
    if value.is_none() {
        api::log_warn(&format!("hook_sparks skipped: {what} not found"));
    }
    value
}

struct HookTargets {
    handles: SparksHandles,
    dlg_setup: Ptr,
    dlg_update: Ptr,
    dlg_play_in: Option<Ptr>,
    tree_setup: Ptr,
}

fn resolve_handles(r: &Resolver<HostIl2Cpp>) -> Option<HookTargets> {
    let msf_class = need(
        il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "MasterSuccessionFactor"),
        "MasterSuccessionFactor",
    )?;
    let sf_class = need(
        r.nested(msf_class, "SuccessionFactor"),
        "MasterSuccessionFactor.SuccessionFactor",
    )?;
    let wtc_class = need(
        il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "WorkTrainedCharaData"),
        "WorkTrainedCharaData",
    )?;
    let tc_class = need(
        r.nested(wtc_class, "TrainedCharaData"),
        "WorkTrainedCharaData.TrainedCharaData",
    )?;
    let sc_class = need(
        r.nested(tc_class, "SuccessionCharaData"),
        "TrainedCharaData.SuccessionCharaData",
    )?;
    let sm_utils = need(
        il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "SingleModeUtils"),
        "SingleModeUtils",
    )?;
    let dlg_class = need(
        il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "DialogSingleModeFactorList"),
        "DialogSingleModeFactorList",
    )?;
    let tree_class = need(
        il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "PartsFactorTree"),
        "PartsFactorTree",
    )?;
    let tree_param_class = need(
        r.nested(tree_class, "SetupParameter"),
        "PartsFactorTree.SetupParameter",
    )?;

    let frame_class = il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "PartsFactorListFrame");
    let content_class = il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "PartsFactorListContent");
    let chara_btn_class = il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "CharacterButton");
    let content_type =
        content_class.and_then(|c| il2cpp::type_object(c, "Gallop.PartsFactorListContent"));

    let handles = SparksHandles {
        sf_group_id_field: need(
            r.field_of(sf_class, "FactorGroupId"),
            "SuccessionFactor.FactorGroupId",
        )?,
        sf_rarity_field: need(r.field_of(sf_class, "Rarity"), "SuccessionFactor.Rarity")?,
        sf_type_field: need(
            r.field_of(sf_class, "FactorType"),
            "SuccessionFactor.FactorType",
        )?,
        sf_name_fn: need(r.method(sf_class, "Name", 1), "SuccessionFactor.Name(1)")?,

        tc_get_name: need(
            r.method(tc_class, "get_Name", 0),
            "TrainedCharaData.get_Name",
        )?,
        tc_get_gp1: need(
            r.method(tc_class, "get_SuccessionChara1", 0),
            "TrainedCharaData.get_SuccessionChara1",
        )?,
        tc_get_gp2: need(
            r.method(tc_class, "get_SuccessionChara2", 0),
            "TrainedCharaData.get_SuccessionChara2",
        )?,
        tc_get_factors: need(
            r.method(tc_class, "GetSortedFactorList", 0),
            "TrainedCharaData.GetSortedFactorList",
        )?,

        sc_get_chara_id: need(
            r.method(sc_class, "get_CharaId", 0),
            "SuccessionCharaData.get_CharaId",
        )?,
        sc_get_factors: need(
            r.method(sc_class, "GetSortedFactorList", 0),
            "SuccessionCharaData.GetSortedFactorList",
        )?,

        get_chara_name_by_id: need(
            r.method(sm_utils, "GetCharaNameByCharaId", 1),
            "SingleModeUtils.GetCharaNameByCharaId(1)",
        )?,

        dlg_tree1_field: need(
            r.field_of(dlg_class, "_factorTree1"),
            "DialogSingleModeFactorList._factorTree1",
        )?,
        dlg_tree2_field: need(
            r.field_of(dlg_class, "_factorTree2"),
            "DialogSingleModeFactorList._factorTree2",
        )?,
        dlg_scroll_rect_field: need(
            r.field_of(dlg_class, "_scrollRectCommon"),
            "DialogSingleModeFactorList._scrollRectCommon",
        )?,
        dlg_content_root_field: need(
            r.field_of(dlg_class, "_contentRootRectTf"),
            "DialogSingleModeFactorList._contentRootRectTf",
        )?,

        tree_parent_frame_field: need(
            r.field_of(tree_class, "_parentFrame"),
            "PartsFactorTree._parentFrame",
        )?,
        tree_gp1_frame_field: need(
            r.field_of(tree_class, "_grandParentFrame1"),
            "PartsFactorTree._grandParentFrame1",
        )?,
        tree_gp2_frame_field: need(
            r.field_of(tree_class, "_grandParentFrame2"),
            "PartsFactorTree._grandParentFrame2",
        )?,
        tree_empty_text_field: need(
            r.field_of(tree_class, "_emptyText"),
            "PartsFactorTree._emptyText",
        )?,
        tree_line_field: need(
            r.field_of(tree_class, "_successionLine"),
            "PartsFactorTree._successionLine",
        )?,
        tree_param_tc_field: need(
            r.field_of(tree_param_class, "ParentTrainedChara"),
            "SetupParameter.ParentTrainedChara",
        )?,

        content_type,
        frame_content_list_field: frame_class
            .and_then(|c| r.field_of(c, "_partsFactorListContentList")),
        frame_chara_btn_field: frame_class.and_then(|c| r.field_of(c, "_characterButton")),
        content_frame_img_field: content_class.and_then(|c| r.field_of(c, "_frame")),
        content_info_btn_field: content_class.and_then(|c| r.field_of(c, "_infoButton")),
        content_factor_field: content_class.and_then(|c| r.field_of(c, "_factor")),
        content_factor_name_field: content_class.and_then(|c| r.field_of(c, "_factorName")),
        chara_btn_my_btn_field: chara_btn_class.and_then(|c| r.field_of(c, "_myButton")),
    };

    let dlg_setup = need(
        r.method(dlg_class, "Setup", 3),
        "DialogSingleModeFactorList.Setup(3)",
    )?;
    let dlg_update = need(
        r.method(dlg_class, "UpdateUI", 2),
        "DialogSingleModeFactorList.UpdateUI(2)",
    )?;
    let dlg_play_in = r.method(dlg_class, "PlayInAnimation", 1);
    let tree_setup = need(r.method(tree_class, "Setup", 2), "PartsFactorTree.Setup(2)")?;

    Some(HookTargets {
        handles,
        dlg_setup,
        dlg_update,
        dlg_play_in,
        tree_setup,
    })
}

unsafe fn extract_factor_list(h: &SparksHandles, list_ptr: Ptr) -> Vec<RawSpark> {
    if list_ptr.is_null() {
        return Vec::new();
    }
    let r = il2cpp::resolver();
    let ptrs = il2cpp::read_list(r, list_ptr);
    let get_name: FactorNameFn = std::mem::transmute(h.sf_name_fn);

    let mut out = Vec::with_capacity(ptrs.len());
    for sf in ptrs {
        if sf.is_null() {
            continue;
        }
        let factor_type: i32 = il2cpp::read_field(r, sf, h.sf_type_field);
        let Some(category) = SparkCategory::from_factor_type(factor_type) else {
            continue;
        };
        let factor_group_id: i32 = il2cpp::read_field(r, sf, h.sf_group_id_field);
        let rarity: i32 = il2cpp::read_field(r, sf, h.sf_rarity_field);
        let name_ptr = get_name(sf, 0, std::ptr::null_mut());
        let Some(name) = il2cpp::read_string(name_ptr) else {
            continue;
        };
        let trimmed = name.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push(RawSpark {
            factor_group_id,
            category,
            name: trimmed.to_string(),
            rarity,
        });
    }
    out
}

unsafe fn extract_gp(h: &SparksHandles, sc: Ptr) -> (String, Vec<RawSpark>) {
    if sc.is_null() {
        return (String::new(), Vec::new());
    }
    let get_chara_id: GetI32Fn = std::mem::transmute(h.sc_get_chara_id);
    let get_factors: GetPtrFn = std::mem::transmute(h.sc_get_factors);
    let get_chara_name: GetCharaNameFn = std::mem::transmute(h.get_chara_name_by_id);

    let chara_id = get_chara_id(sc, std::ptr::null_mut());
    let owner_name = if chara_id > 0 {
        il2cpp::read_string(get_chara_name(chara_id, std::ptr::null_mut()))
            .unwrap_or_default()
            .trim()
            .to_string()
    } else {
        String::new()
    };
    let factors = extract_factor_list(h, get_factors(sc, std::ptr::null_mut()));
    (owner_name, factors)
}

unsafe fn extract_parent(h: &SparksHandles, tc: Ptr) -> Option<ParentRawSparks> {
    if tc.is_null() {
        return None;
    }
    let get_name: GetPtrFn = std::mem::transmute(h.tc_get_name);
    let get_factors: GetPtrFn = std::mem::transmute(h.tc_get_factors);
    let get_gp1: GetPtrFn = std::mem::transmute(h.tc_get_gp1);
    let get_gp2: GetPtrFn = std::mem::transmute(h.tc_get_gp2);

    let name = il2cpp::read_string(get_name(tc, std::ptr::null_mut()))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Parent".to_string());

    let self_sparks = extract_factor_list(h, get_factors(tc, std::ptr::null_mut()));
    let (gp1_name, gp1_sparks) = extract_gp(h, get_gp1(tc, std::ptr::null_mut()));
    let (gp2_name, gp2_sparks) = extract_gp(h, get_gp2(tc, std::ptr::null_mut()));

    if self_sparks.is_empty() && gp1_sparks.is_empty() && gp2_sparks.is_empty() {
        return None;
    }

    Some(ParentRawSparks {
        name,
        self_sparks,
        gp1_name,
        gp1_sparks,
        gp2_name,
        gp2_sparks,
    })
}

fn clean_factor_label(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(pos) = trimmed.rfind(" Lv.") {
        return trimmed[..pos].trim_end().to_string();
    }
    trimmed.to_string()
}

unsafe fn inspect_content_item(
    h: &SparksHandles,
    content: Ptr,
    parent_idx: usize,
    bindings: &mut InteractiveBindings,
) {
    if content.is_null() {
        return;
    }
    let r = il2cpp::resolver();

    let on_click = h
        .content_info_btn_field
        .map(|f| il2cpp::read_field::<_, Ptr>(r, content, f))
        .map(|btn| ui_text::button_get_on_click(btn))
        .unwrap_or(std::ptr::null_mut());

    if let Some(factor_f) = h.content_factor_field {
        let sf: Ptr = il2cpp::read_field(r, content, factor_f);
        if !sf.is_null() {
            let factor_type: i32 = il2cpp::read_field(r, sf, h.sf_type_field);
            if let Some(category) = SparkCategory::from_factor_type(factor_type) {
                let factor_group_id: i32 = il2cpp::read_field(r, sf, h.sf_group_id_field);
                let rarity: i32 = il2cpp::read_field(r, sf, h.sf_rarity_field);

                if bindings.white_pill_sprite.is_null() && category.is_white() {
                    if let Some(img_f) = h.content_frame_img_field {
                        let img: Ptr = il2cpp::read_field(r, content, img_f);
                        let sprite = ui_text::image_get_sprite(img);
                        if !sprite.is_null() {
                            bindings.white_pill_sprite = sprite;
                            CACHED_WHITE_SPRITE.store(sprite as usize, Ordering::Relaxed);
                        }
                    }
                }

                if !on_click.is_null() {
                    let key = (parent_idx, factor_group_id, category);
                    let replace = match bindings.spark_clicks.get(&key) {
                        Some(&(prev_rarity, _)) => rarity > prev_rarity,
                        None => true,
                    };
                    if replace {
                        bindings.spark_clicks.insert(key, (rarity, on_click));
                    }
                }
            }
        }
    }

    if !on_click.is_null() {
        if let Some(name_f) = h.content_factor_name_field {
            let name_comp: Ptr = il2cpp::read_field(r, content, name_f);
            if let Some(raw_name) = ui_text::text_get_string(name_comp) {
                let clean = clean_factor_label(&raw_name);
                if !clean.is_empty() {
                    bindings
                        .spark_clicks_by_name
                        .entry((parent_idx, clean))
                        .or_insert(on_click);
                }
            }
        }
    }
}

unsafe fn collect_tree_bindings(
    h: &SparksHandles,
    tree: Ptr,
    parent_idx: usize,
    bindings: &mut InteractiveBindings,
) {
    if tree.is_null() || parent_idx >= 2 {
        return;
    }
    let r = il2cpp::resolver();
    let frames = [
        il2cpp::read_field::<_, Ptr>(r, tree, h.tree_parent_frame_field),
        il2cpp::read_field::<_, Ptr>(r, tree, h.tree_gp1_frame_field),
        il2cpp::read_field::<_, Ptr>(r, tree, h.tree_gp2_frame_field),
    ];

    if !frames[0].is_null() {
        if let (Some(chara_btn_f), Some(my_btn_f)) =
            (h.frame_chara_btn_field, h.chara_btn_my_btn_field)
        {
            let chara_btn: Ptr = il2cpp::read_field(r, frames[0], chara_btn_f);
            if !chara_btn.is_null() {
                let my_btn: Ptr = il2cpp::read_field(r, chara_btn, my_btn_f);
                let on_click = ui_text::button_get_on_click(my_btn);
                if !on_click.is_null() {
                    bindings.parent_clicks[parent_idx] = on_click;
                }
            }
        }
    }

    let mut seen: HashSet<usize> = HashSet::new();
    for frame in frames {
        if frame.is_null() {
            continue;
        }
        if let Some(list_f) = h.frame_content_list_field {
            let content_list: Ptr = il2cpp::read_field(r, frame, list_f);
            for content in il2cpp::read_list(r, content_list) {
                if !content.is_null() && seen.insert(content as usize) {
                    inspect_content_item(h, content, parent_idx, bindings);
                }
            }
        }
        if let Some(content_ty) = h.content_type {
            for content in ui_text::get_components_in_children(frame, content_ty, true) {
                if !content.is_null() && seen.insert(content as usize) {
                    inspect_content_item(h, content, parent_idx, bindings);
                }
            }
        }
    }

    if seen.is_empty() {
        if let Some(content_ty) = h.content_type {
            for content in ui_text::get_components_in_children(tree, content_ty, true) {
                if !content.is_null() && seen.insert(content as usize) {
                    inspect_content_item(h, content, parent_idx, bindings);
                }
            }
        }
    }

    if bindings.white_pill_sprite.is_null() {
        let cached = CACHED_WHITE_SPRITE.load(Ordering::Relaxed);
        if cached != 0 {
            bindings.white_pill_sprite = cached as Ptr;
        }
    }
}

unsafe fn render_plan(
    parent_component: Ptr,
    root_name: &str,
    plan: &LayoutPlan,
    add_layout_element: bool,
    bindings: &InteractiveBindings,
) -> Option<Ptr> {
    let (root_rt, layer) = ui_text::create_panel_root(
        parent_component,
        root_name,
        plan.width,
        plan.height,
        add_layout_element,
    )?;

    for elem in &plan.elements {
        match elem {
            LayoutElement::Box(b) => {
                let sprite = match b.visual_kind {
                    BoxVisualKind::Plain => std::ptr::null_mut(),
                    BoxVisualKind::WhitePill
                    | BoxVisualKind::BluePill
                    | BoxVisualKind::PinkPill
                    | BoxVisualKind::GreenPill => bindings.white_pill_sprite,
                };
                let on_click = match &b.click_target {
                    ClickTarget::None => std::ptr::null_mut(),
                    ClickTarget::ParentHeader(idx) => bindings
                        .parent_clicks
                        .get(*idx)
                        .copied()
                        .unwrap_or_default(),
                    ClickTarget::Spark {
                        parent_idx,
                        factor_group_id,
                        category,
                        name,
                    } => bindings
                        .spark_clicks
                        .get(&(*parent_idx, *factor_group_id, *category))
                        .map(|&(_, ev)| ev)
                        .or_else(|| {
                            bindings
                                .spark_clicks_by_name
                                .get(&(*parent_idx, name.clone()))
                                .copied()
                        })
                        .unwrap_or_default(),
                };
                ui_text::add_box(
                    root_rt,
                    layer,
                    &BoxSpec {
                        name: &b.name,
                        x: b.x,
                        y: b.y,
                        w: b.w,
                        h: b.h,
                        color: b.color,
                        sprite,
                        raycast_target: b.raycast_target,
                        on_click,
                    },
                );
            }
            LayoutElement::Text(t) => {
                ui_text::add_fitted_text(
                    root_rt,
                    layer,
                    &FittedTextSpec {
                        name: &t.name,
                        text: &t.text,
                        x: t.x,
                        y: t.y,
                        w: t.w,
                        h: t.h,
                        font_size: t.font_size,
                        min_font_size: t.min_font_size,
                        best_fit: t.best_fit,
                        alignment: t.alignment,
                        bold: t.bold,
                        color: t.color,
                        outline_color: t.outline_color,
                        wrap_horizontal: t.wrap_horizontal,
                    },
                );
            }
        }
    }
    Some(root_rt)
}

unsafe fn apply_dialog_list(dlg: Ptr, tc1: Ptr, tc2: Ptr) {
    let Some(h) = HANDLES.get() else { return };
    if dlg.is_null() {
        return;
    }
    let r = il2cpp::resolver();
    let tree1: Ptr = il2cpp::read_field(r, dlg, h.dlg_tree1_field);
    let tree2: Ptr = il2cpp::read_field(r, dlg, h.dlg_tree2_field);
    let scroll_rect: Ptr = il2cpp::read_field(r, dlg, h.dlg_scroll_rect_field);
    let content_rt: Ptr = il2cpp::read_field(r, dlg, h.dlg_content_root_field);
    if content_rt.is_null() {
        return;
    }

    let cfg = config::snapshot();
    if !cfg.enabled || !cfg.compact_sparks_list {
        ui_text::set_component_active(tree1, true);
        ui_text::set_component_active(tree2, true);
        ui_text::remove_child_if_exists(content_rt, LIST_CHILD_NAME);
        ui_text::force_rebuild_layout(content_rt);
        return;
    }

    let p1 = extract_parent(h, tc1).map(|raw| sparks_layout::summarize_parent(&raw));
    let p2 = extract_parent(h, tc2).map(|raw| sparks_layout::summarize_parent(&raw));

    let sr_tf = ui_text::component_transform(scroll_rect);
    let dlg_tf = ui_text::component_transform(dlg);
    ui_text::force_rebuild_layout(content_rt);
    if !sr_tf.is_null() {
        ui_text::force_rebuild_layout(sr_tf);
    }

    let view_size = ui_text::scroll_rect_viewport_size(scroll_rect);
    let sr_rect = ui_text::get_rect_raw(sr_tf);
    let content_rect = ui_text::get_rect_raw(content_rt);
    let dlg_rect = ui_text::get_rect_raw(dlg_tf);

    let vw = view_size
        .map(|s| s[0])
        .filter(|&w| w > 200.0)
        .or_else(|| sr_rect.map(|r| r[2]).filter(|&w| w > 200.0))
        .or_else(|| content_rect.map(|r| r[2]).filter(|&w| w > 200.0))
        .or_else(|| dlg_rect.map(|r| r[2]).filter(|&w| w > 200.0))
        .map(|w| (w - 20.0).max(320.0))
        .unwrap_or(968.0);
    let vh = view_size
        .map(|s| s[1])
        .filter(|&v| v > 200.0)
        .or_else(|| sr_rect.map(|r| r[3]).filter(|&v| v > 200.0))
        .or_else(|| dlg_rect.map(|r| r[3]).filter(|&v| v > 200.0))
        .map(|h_val| (h_val - 16.0).max(320.0))
        .unwrap_or(1680.0);

    let mut bindings = InteractiveBindings::default();
    let plan = match (&p1, &p2) {
        (Some(s1), Some(s2)) => {
            collect_tree_bindings(h, tree1, 0, &mut bindings);
            collect_tree_bindings(h, tree2, 1, &mut bindings);
            Some(sparks_layout::layout_two_parents(
                s1,
                s2,
                vw,
                vh,
                cfg.sparks_font_scale,
            ))
        }
        (Some(s1), None) => {
            collect_tree_bindings(h, tree1, 0, &mut bindings);
            Some(sparks_layout::layout_single_parent(
                s1,
                vw,
                vh,
                cfg.sparks_font_scale,
            ))
        }
        (None, Some(s2)) => {
            collect_tree_bindings(h, tree2, 0, &mut bindings);
            Some(sparks_layout::layout_single_parent(
                s2,
                vw,
                vh,
                cfg.sparks_font_scale,
            ))
        }
        (None, None) => None,
    };

    let Some(plan) = plan else {
        ui_text::set_component_active(tree1, true);
        ui_text::set_component_active(tree2, true);
        ui_text::remove_child_if_exists(content_rt, LIST_CHILD_NAME);
        ui_text::force_rebuild_layout(content_rt);
        return;
    };

    ui_text::set_component_active(tree1, false);
    ui_text::set_component_active(tree2, false);
    if render_plan(content_rt, LIST_CHILD_NAME, &plan, true, &bindings).is_some() {
        ui_text::force_rebuild_layout(content_rt);
        ui_text::scroll_rect_reset_top(scroll_rect);
        if cfg.debug_log {
            api::log_info(&format!(
                "CompactSparksList built tier={} fits={} view={:?} sr={:?} content={:?} dlg={:?} chosen={}x{} size={}x{} sprite={} clicks={}+by_name={}",
                plan.tier,
                plan.fits_viewport,
                view_size,
                sr_rect,
                content_rect,
                dlg_rect,
                vw as i32,
                vh as i32,
                plan.width as i32,
                plan.height as i32,
                !bindings.white_pill_sprite.is_null(),
                bindings.spark_clicks.len(),
                bindings.spark_clicks_by_name.len()
            ));
        }
    } else {
        ui_text::set_component_active(tree1, true);
        ui_text::set_component_active(tree2, true);
    }
}

unsafe fn set_tree_originals_active(h: &SparksHandles, tree: Ptr, active: bool) {
    let r = il2cpp::resolver();
    let parent_frame: Ptr = il2cpp::read_field(r, tree, h.tree_parent_frame_field);
    let gp1_frame: Ptr = il2cpp::read_field(r, tree, h.tree_gp1_frame_field);
    let gp2_frame: Ptr = il2cpp::read_field(r, tree, h.tree_gp2_frame_field);
    let line: Ptr = il2cpp::read_field(r, tree, h.tree_line_field);
    ui_text::set_component_active(parent_frame, active);
    ui_text::set_component_active(gp1_frame, active);
    ui_text::set_component_active(gp2_frame, active);
    ui_text::set_component_active(line, active);
    if !active {
        let empty_text: Ptr = il2cpp::read_field(r, tree, h.tree_empty_text_field);
        ui_text::set_component_active(empty_text, false);
    }
}

unsafe fn restore_tree_originals(h: &SparksHandles, tree: Ptr, tree_parent_tf: Ptr) {
    ui_text::remove_child_if_exists(tree, TREE_CHILD_NAME);
    if !tree_parent_tf.is_null() {
        ui_text::remove_child_if_exists(tree_parent_tf, TREE_CHILD_NAME);
    }
    ui_text::set_component_ignore_layout(tree, false);
    ui_text::set_component_layout_size(tree, -1.0, -1.0, -1.0, -1.0);
    set_tree_originals_active(h, tree, true);
    if !tree_parent_tf.is_null() {
        ui_text::force_rebuild_layout(tree_parent_tf);
    }
}

unsafe fn apply_parts_tree(tree: Ptr, param: Ptr) {
    let Some(h) = HANDLES.get() else { return };
    if tree.is_null() {
        return;
    }

    let tree_tf = ui_text::component_transform(tree);
    let tree_parent_tf = ui_text::transform_parent(tree_tf);

    let cfg = config::snapshot();
    if !cfg.enabled || !cfg.compact_sparks_detail || param.is_null() {
        restore_tree_originals(h, tree, tree_parent_tf);
        return;
    }

    let r = il2cpp::resolver();
    let tc: Ptr = il2cpp::read_field(r, param, h.tree_param_tc_field);
    let Some(raw) = extract_parent(h, tc) else {
        restore_tree_originals(h, tree, tree_parent_tf);
        return;
    };

    let summary = sparks_layout::summarize_parent(&raw);
    let sr = ui_text::find_parent_scroll_rect(tree);
    let content_rt = ui_text::scroll_rect_content(sr);

    ui_text::force_rebuild_layout(tree_tf);
    if !tree_parent_tf.is_null() {
        ui_text::force_rebuild_layout(tree_parent_tf);
    }
    if !content_rt.is_null() {
        ui_text::force_rebuild_layout(content_rt);
    }

    let sr_view = ui_text::scroll_rect_viewport_size(sr);
    let parent_rect = ui_text::get_rect_raw(tree_parent_tf);
    let content_rect = ui_text::get_rect_raw(content_rt);
    let tree_rect = ui_text::get_rect_raw(tree_tf);

    let vw_raw = parent_rect
        .map(|r| r[2])
        .filter(|&w| (300.0..=1120.0).contains(&w))
        .or_else(|| {
            content_rect
                .map(|r| r[2])
                .filter(|&w| (300.0..=1120.0).contains(&w))
        })
        .or_else(|| {
            tree_rect
                .map(|r| r[2])
                .filter(|&w| (300.0..=1120.0).contains(&w))
        })
        .unwrap_or(980.0);
    let vw = if vw_raw >= 980.0 {
        vw_raw - 16.0
    } else {
        vw_raw
    };
    let vh = sr_view
        .map(|s| (s[1] * 0.65).clamp(420.0, 620.0))
        .unwrap_or(520.0);

    let mut bindings = InteractiveBindings::default();
    collect_tree_bindings(h, tree, 0, &mut bindings);

    let plan = sparks_layout::layout_single_parent(&summary, vw, vh, cfg.sparks_font_scale);

    ui_text::remove_child_if_exists(tree, TREE_CHILD_NAME);
    if !tree_parent_tf.is_null() {
        ui_text::remove_child_if_exists(tree_parent_tf, TREE_CHILD_NAME);
    }

    let hosted_in_parent = !tree_parent_tf.is_null();
    let host_tf = if hosted_in_parent {
        tree_parent_tf
    } else {
        tree
    };

    if hosted_in_parent {
        ui_text::set_component_ignore_layout(tree, true);
    } else {
        ui_text::set_component_layout_size(tree, plan.width, plan.width, plan.height, plan.height);
    }
    set_tree_originals_active(h, tree, false);

    if let Some(panel_rt) = render_plan(host_tf, TREE_CHILD_NAME, &plan, true, &bindings) {
        if hosted_in_parent {
            let tree_idx = ui_text::get_sibling_index(tree_tf);
            if tree_idx >= 0 {
                ui_text::set_sibling_index(panel_rt, tree_idx + 1);
            }
            ui_text::force_rebuild_layout(tree_parent_tf);
        } else {
            ui_text::force_rebuild_layout(tree_tf);
        }
        if !content_rt.is_null() {
            ui_text::force_rebuild_layout(content_rt);
        }
        ui_text::scroll_rect_reset_top(sr);
        if cfg.debug_log {
            api::log_info(&format!(
                "CompactSparksTree built tier={} fits={} hosted_in_parent={} sr={:?} parent={:?} content={:?} tree={:?} chosen={}x{} size={}x{} sprite={} clicks={}+by_name={}",
                plan.tier,
                plan.fits_viewport,
                hosted_in_parent,
                sr_view,
                parent_rect,
                content_rect,
                tree_rect,
                vw as i32,
                vh as i32,
                plan.width as i32,
                plan.height as i32,
                !bindings.white_pill_sprite.is_null(),
                bindings.spark_clicks.len(),
                bindings.spark_clicks_by_name.len()
            ));
        }
    } else {
        restore_tree_originals(h, tree, tree_parent_tf);
    }
}

unsafe extern "C" fn hook_dialog_setup(this: Ptr, tc1: Ptr, tc2: Ptr, disp_stack: i32, mi: Ptr) {
    if let Ok(mut map) = dialog_charas_map().lock() {
        map.insert(this as usize, (tc1 as usize, tc2 as usize));
    }
    if let Some(orig) =
        il2cpp::trampoline(hook_dialog_setup as *mut c_void, "DialogFactorList.Setup")
    {
        let f: DialogFactorSetupFn = std::mem::transmute(orig);
        f(this, tc1, tc2, disp_stack, mi);
    }
    apply_dialog_list(this, tc1, tc2);
}

unsafe extern "C" fn hook_dialog_update(this: Ptr, tc1: Ptr, tc2: Ptr, mi: Ptr) {
    if let Ok(mut map) = dialog_charas_map().lock() {
        map.insert(this as usize, (tc1 as usize, tc2 as usize));
    }
    if let Some(orig) = il2cpp::trampoline(
        hook_dialog_update as *mut c_void,
        "DialogFactorList.UpdateUI",
    ) {
        let f: DialogFactorUpdateFn = std::mem::transmute(orig);
        f(this, tc1, tc2, mi);
    }
    apply_dialog_list(this, tc1, tc2);
}

unsafe extern "C" fn hook_dialog_play_in(this: Ptr, disp_stack: i32, mi: Ptr) {
    if let Some(orig) = il2cpp::trampoline(
        hook_dialog_play_in as *mut c_void,
        "DialogFactorList.PlayInAnimation",
    ) {
        let f: DialogPlayInFn = std::mem::transmute(orig);
        f(this, disp_stack, mi);
    }
    let pair = dialog_charas_map()
        .lock()
        .ok()
        .and_then(|map| map.get(&(this as usize)).copied());
    if let Some((tc1_addr, tc2_addr)) = pair {
        apply_dialog_list(this, tc1_addr as Ptr, tc2_addr as Ptr);
    }
}

unsafe extern "C" fn hook_parts_tree_setup(this: Ptr, param: Ptr, hash: i32, mi: Ptr) {
    if let Some(orig) = il2cpp::trampoline(
        hook_parts_tree_setup as *mut c_void,
        "PartsFactorTree.Setup(2)",
    ) {
        let f: PartsTreeSetupFn = std::mem::transmute(orig);
        f(this, param, hash, mi);
    }
    apply_parts_tree(this, param);
}

pub fn install() -> bool {
    let r = il2cpp::resolver();
    let Some(targets) = resolve_handles(r) else {
        return false;
    };
    let _ = HANDLES.set(targets.handles);

    let ok_setup = il2cpp::install_hook(
        targets.dlg_setup,
        hook_dialog_setup as *mut c_void,
        "DialogSingleModeFactorList.Setup",
    );
    let ok_update = il2cpp::install_hook(
        targets.dlg_update,
        hook_dialog_update as *mut c_void,
        "DialogSingleModeFactorList.UpdateUI",
    );
    if let Some(play_in) = targets.dlg_play_in {
        let _ = il2cpp::install_hook(
            play_in,
            hook_dialog_play_in as *mut c_void,
            "DialogSingleModeFactorList.PlayInAnimation",
        );
    }
    let ok_tree = il2cpp::install_hook(
        targets.tree_setup,
        hook_parts_tree_setup as *mut c_void,
        "PartsFactorTree.Setup(2)",
    );

    ok_setup || ok_update || ok_tree
}
