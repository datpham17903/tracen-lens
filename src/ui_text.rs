//! Create, style, and position Unity `UI.Text` labels inside existing UI elements,
//! plus measure Flash/Renderer local bounds for exact icon/bar placement.

use crate::api;
use crate::il2cpp::{self, HostIl2Cpp, Ptr, Resolver};
use std::sync::OnceLock;

const CORE_IMAGES: [&str; 2] = ["UnityEngine.CoreModule", "UnityEngine.CoreModule.dll"];
const UI_MODULE_IMAGES: [&str; 2] = ["UnityEngine.UIModule", "UnityEngine.UIModule.dll"];
const UI_IMAGES: [&str; 2] = ["UnityEngine.UI", "UnityEngine.UI.dll"];
const UMA_IMAGES: [&str; 2] = ["umamusume", "umamusume.dll"];

const CORE_NS: &str = "UnityEngine";
const UI_NS: &str = "UnityEngine.UI";
const UMA_NS: &str = "Gallop";

pub const TEXT_ANCHOR_MIDDLE_LEFT: i32 = 3;
pub const TEXT_ANCHOR_MIDDLE_CENTER: i32 = 4;
pub const TEXT_ANCHOR_MIDDLE_RIGHT: i32 = 5;

const FONT_STYLE_NORMAL: i32 = 0;
const FONT_STYLE_BOLD: i32 = 1;
const HORIZONTAL_WRAP_WRAP: i32 = 0;
const VERTICAL_WRAP_TRUNCATE: i32 = 0;
const OVERFLOW_MODE: i32 = 1; // HorizontalWrapMode.Overflow / VerticalWrapMode.Overflow

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Bounds {
    center: [f32; 3],
    extents: [f32; 3],
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalBounds {
    pub min_x: f32,
    pub max_x: f32,
    pub min_y: f32,
    pub max_y: f32,
}

impl LocalBounds {
    pub fn width(&self) -> f32 {
        self.max_x - self.min_x
    }

    pub fn height(&self) -> f32 {
        self.max_y - self.min_y
    }

    pub fn center_x(&self) -> f32 {
        (self.min_x + self.max_x) * 0.5
    }

    pub fn center_y(&self) -> f32 {
        (self.min_y + self.max_y) * 0.5
    }

    pub fn is_valid(&self) -> bool {
        let w = self.width();
        let h = self.height();
        w.is_finite()
            && h.is_finite()
            && self.min_x.is_finite()
            && self.min_y.is_finite()
            && w > 1.0
            && h > 1.0
            && w < 2000.0
            && h < 2000.0
    }
}

#[derive(Debug, Clone, Copy)]
pub struct LabelSpec<'a> {
    pub child_name: &'a str,
    pub text: &'a str,
    pub font_size: i32,
    pub color: [f32; 4],
    pub outline_color: [f32; 4],
    pub outline_distance: [f32; 2],
    pub shadow_color: Option<[f32; 4]>,
    pub alignment: i32,
    pub pivot: [f32; 2],
    pub anchored_position: [f32; 2],
    pub size_delta: [f32; 2],
    pub bold: bool,
    pub rich_text: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct BoxSpec<'a> {
    pub name: &'a str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [f32; 4],
    pub sprite: Ptr,
    pub raycast_target: bool,
    pub on_click: Ptr,
}

#[derive(Debug, Clone, Copy)]
pub struct FittedTextSpec<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub font_size: i32,
    pub min_font_size: i32,
    pub best_fit: bool,
    pub alignment: i32,
    pub bold: bool,
    pub color: [f32; 4],
    pub outline_color: Option<[f32; 4]>,
    pub wrap_horizontal: bool,
}

type FindObjectOfTypeFn = unsafe extern "C" fn(ty: Ptr, mi: Ptr) -> Ptr;
type StaticPtrVoidFn = unsafe extern "C" fn(arg: Ptr, mi: Ptr);
type GameObjectCtorFn = unsafe extern "C" fn(this: Ptr, name: Ptr, mi: Ptr);
type AddComponentFn = unsafe extern "C" fn(this: Ptr, ty: Ptr, mi: Ptr) -> Ptr;
type GetComponentFn = unsafe extern "C" fn(this: Ptr, ty: Ptr, mi: Ptr) -> Ptr;
type GetComponentInParentFn =
    unsafe extern "C" fn(this: Ptr, ty: Ptr, include_inactive: u8, mi: Ptr) -> Ptr;
type GetComponentsInternalFn = unsafe extern "C" fn(
    this: Ptr,
    ty: Ptr,
    use_search_type_as_array_return_type: u8,
    recursive: u8,
    include_inactive: u8,
    reverse: u8,
    result_list: Ptr,
    mi: Ptr,
) -> Ptr;
type GetPtrFn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> Ptr;
type GetI32Fn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> i32;
type SetI32Fn = unsafe extern "C" fn(this: Ptr, value: i32, mi: Ptr);
type SetBoolFn = unsafe extern "C" fn(this: Ptr, value: u8, mi: Ptr);
type GetBoolFn = unsafe extern "C" fn(this: Ptr, mi: Ptr) -> u8;
type NoArgVoidFn = unsafe extern "C" fn(this: Ptr, mi: Ptr);
type FindTransformFn = unsafe extern "C" fn(this: Ptr, name: Ptr, mi: Ptr) -> Ptr;
type SetParentFn = unsafe extern "C" fn(this: Ptr, parent: Ptr, world_position_stays: u8, mi: Ptr);
type SetVec3PtrFn = unsafe extern "C" fn(this: Ptr, value: *const [f32; 3], mi: Ptr);
type InverseTransformPointFn =
    unsafe extern "C" fn(this: Ptr, position: *const [f32; 3], ret: *mut [f32; 3], mi: Ptr);
type GetRectInjectedFn = unsafe extern "C" fn(this: Ptr, ret: *mut [f32; 4], mi: Ptr);
type GetVec2InjectedFn = unsafe extern "C" fn(this: Ptr, ret: *mut [f32; 2], mi: Ptr);
type SetVec2PtrFn = unsafe extern "C" fn(this: Ptr, value: *const [f32; 2], mi: Ptr);
type GetBoundsInjectedFn = unsafe extern "C" fn(this: Ptr, ret: *mut Bounds, mi: Ptr);
type SetPtrFn = unsafe extern "C" fn(this: Ptr, value: Ptr, mi: Ptr);
type SetF32Fn = unsafe extern "C" fn(this: Ptr, value: f32, mi: Ptr);

struct OutlineHandles {
    outline_type: Ptr,
    effect_color_field: Ptr,
    effect_distance_field: Ptr,
}

struct ShadowHandles {
    shadow_class: Ptr,
    shadow_type: Ptr,
    effect_color_field: Ptr,
    effect_distance_field: Ptr,
}

struct CanvasHandles {
    canvas_type: Ptr,
    set_override_sorting: Ptr,
    set_sorting_layer_id: Ptr,
    set_sorting_order: Ptr,
}

struct PanelHandles {
    image_type: Ptr,
    button_type: Ptr,
    layout_element_type: Ptr,
    scroll_rect_type: Ptr,

    obj_set_name: Ptr,
    obj_destroy: Ptr,
    comp_get_in_parent: Ptr,
    tf_get_parent: Ptr,
    tf_get_sibling_index: Ptr,
    tf_set_sibling_index: Ptr,

    img_get_sprite: Ptr,
    img_set_sprite: Ptr,
    img_set_type: Ptr,

    btn_get_on_click: Ptr,
    btn_set_on_click: Ptr,

    text_set_best_fit: Ptr,
    text_set_min_size: Ptr,
    text_set_max_size: Ptr,

    le_set_min_width: Ptr,
    le_set_min_height: Ptr,
    le_set_preferred_width: Ptr,
    le_set_preferred_height: Ptr,
    le_set_ignore_layout: Ptr,

    layout_force_rebuild: Ptr,

    sr_get_content: Ptr,
    sr_get_view_rect: Ptr,
    sr_set_v_norm_pos: Ptr,
}

struct Handles {
    game_object_class: Ptr,
    rect_transform_type: Ptr,
    text_type: Ptr,
    renderer_type: Ptr,
    text_common_type: Ptr,

    find_object_of_type: Ptr,
    go_ctor: Ptr,
    go_add_component: Ptr,
    go_get_component: Ptr,
    go_get_components_internal: Ptr,
    go_get_transform: Ptr,
    go_get_layer: Ptr,
    go_set_layer: Ptr,
    go_set_active: Ptr,

    comp_get_transform: Ptr,
    comp_get_game_object: Ptr,
    comp_get_component: Ptr,

    tf_find: Ptr,
    tf_set_parent: Ptr,
    tf_set_local_scale: Ptr,
    tf_inverse_transform_point: Ptr,

    rt_get_rect: Ptr,
    rt_get_anchored_pos: Ptr,
    rt_set_anchor_min: Ptr,
    rt_set_anchor_max: Ptr,
    rt_set_pivot: Ptr,
    rt_set_anchored_pos: Ptr,
    rt_set_size_delta: Ptr,

    renderer_get_enabled: Ptr,
    renderer_get_bounds: Ptr,
    renderer_get_sorting_layer_id: Option<Ptr>,
    renderer_get_sorting_order: Option<Ptr>,

    text_get_font: Ptr,
    text_set_font: Ptr,
    text_assign_default_font: Ptr,
    text_get_text: Ptr,
    text_set_text: Ptr,
    text_set_font_size: Ptr,
    text_set_font_style: Ptr,
    text_set_alignment: Ptr,
    text_set_h_overflow: Ptr,
    text_set_v_overflow: Ptr,
    text_set_rich_text: Ptr,

    graphic_set_raycast_target: Ptr,
    graphic_set_all_dirty: Ptr,
    graphic_color_field: Ptr,

    outline: Option<OutlineHandles>,
    shadow: Option<ShadowHandles>,
    canvas: Option<CanvasHandles>,
    panel: Option<PanelHandles>,
}

unsafe impl Send for Handles {}
unsafe impl Sync for Handles {}

static HANDLES: OnceLock<Option<Handles>> = OnceLock::new();

fn handles() -> Option<&'static Handles> {
    HANDLES.get()?.as_ref()
}

fn need(value: Option<Ptr>, what: &str) -> Option<Ptr> {
    if value.is_none() {
        api::log_warn(&format!("ui_text disabled: {what} not found"));
    }
    value
}

fn init_outline(r: &Resolver<HostIl2Cpp>) -> Option<OutlineHandles> {
    let outline_class = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "Outline")?;
    let outline_type = il2cpp::type_object(outline_class, "UnityEngine.UI.Outline")?;
    let effect_color_field = r.field_of(outline_class, "m_EffectColor")?;
    let effect_distance_field = r.field_of(outline_class, "m_EffectDistance")?;
    Some(OutlineHandles {
        outline_type,
        effect_color_field,
        effect_distance_field,
    })
}

fn init_shadow(r: &Resolver<HostIl2Cpp>) -> Option<ShadowHandles> {
    let shadow_class = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "Shadow")?;
    let shadow_type = il2cpp::type_object(shadow_class, "UnityEngine.UI.Shadow")?;
    let effect_color_field = r.field_of(shadow_class, "m_EffectColor")?;
    let effect_distance_field = r.field_of(shadow_class, "m_EffectDistance")?;
    Some(ShadowHandles {
        shadow_class,
        shadow_type,
        effect_color_field,
        effect_distance_field,
    })
}

fn init_canvas(r: &Resolver<HostIl2Cpp>) -> Option<CanvasHandles> {
    let canvas_class = il2cpp::class_in(r, &UI_MODULE_IMAGES, CORE_NS, "Canvas")?;
    let canvas_type = il2cpp::type_object(canvas_class, "UnityEngine.Canvas")?;
    let set_override_sorting = r.method(canvas_class, "set_overrideSorting", 1)?;
    let set_sorting_layer_id = r.method(canvas_class, "set_sortingLayerID", 1)?;
    let set_sorting_order = r.method(canvas_class, "set_sortingOrder", 1)?;
    Some(CanvasHandles {
        canvas_type,
        set_override_sorting,
        set_sorting_layer_id,
        set_sorting_order,
    })
}

fn init_panel(
    r: &Resolver<HostIl2Cpp>,
    unity_obj: Ptr,
    component: Ptr,
    transform: Ptr,
    ui_text: Ptr,
) -> Option<PanelHandles> {
    let image = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "Image")?;
    let button = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "Button")?;
    let layout_element = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "LayoutElement")?;
    let layout_rebuilder = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "LayoutRebuilder")?;
    let scroll_rect = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "ScrollRect")?;

    let image_type = il2cpp::type_object(image, "UnityEngine.UI.Image")?;
    let button_type = il2cpp::type_object(button, "UnityEngine.UI.Button")?;
    let layout_element_type = il2cpp::type_object(layout_element, "UnityEngine.UI.LayoutElement")?;
    let scroll_rect_type = il2cpp::type_object(scroll_rect, "UnityEngine.UI.ScrollRect")?;

    Some(PanelHandles {
        image_type,
        button_type,
        layout_element_type,
        scroll_rect_type,

        obj_set_name: need(r.method(unity_obj, "set_name", 1), "Object.set_name(1)")?,
        obj_destroy: need(r.method(unity_obj, "Destroy", 1), "Object.Destroy(1)")?,
        comp_get_in_parent: need(
            r.method(component, "GetComponentInParent", 2),
            "Component.GetComponentInParent(2)",
        )?,
        tf_get_parent: need(
            r.method(transform, "get_parent", 0),
            "Transform.get_parent(0)",
        )?,
        tf_get_sibling_index: need(
            r.method(transform, "GetSiblingIndex", 0),
            "Transform.GetSiblingIndex(0)",
        )?,
        tf_set_sibling_index: need(
            r.method(transform, "SetSiblingIndex", 1),
            "Transform.SetSiblingIndex(1)",
        )?,

        img_get_sprite: need(r.method(image, "get_sprite", 0), "Image.get_sprite(0)")?,
        img_set_sprite: need(r.method(image, "set_sprite", 1), "Image.set_sprite(1)")?,
        img_set_type: need(r.method(image, "set_type", 1), "Image.set_type(1)")?,

        btn_get_on_click: need(r.method(button, "get_onClick", 0), "Button.get_onClick(0)")?,
        btn_set_on_click: need(r.method(button, "set_onClick", 1), "Button.set_onClick(1)")?,

        text_set_best_fit: need(
            r.method(ui_text, "set_resizeTextForBestFit", 1),
            "Text.set_resizeTextForBestFit(1)",
        )?,
        text_set_min_size: need(
            r.method(ui_text, "set_resizeTextMinSize", 1),
            "Text.set_resizeTextMinSize(1)",
        )?,
        text_set_max_size: need(
            r.method(ui_text, "set_resizeTextMaxSize", 1),
            "Text.set_resizeTextMaxSize(1)",
        )?,

        le_set_min_width: need(
            r.method(layout_element, "set_minWidth", 1),
            "LayoutElement.set_minWidth(1)",
        )?,
        le_set_min_height: need(
            r.method(layout_element, "set_minHeight", 1),
            "LayoutElement.set_minHeight(1)",
        )?,
        le_set_preferred_width: need(
            r.method(layout_element, "set_preferredWidth", 1),
            "LayoutElement.set_preferredWidth(1)",
        )?,
        le_set_preferred_height: need(
            r.method(layout_element, "set_preferredHeight", 1),
            "LayoutElement.set_preferredHeight(1)",
        )?,
        le_set_ignore_layout: need(
            r.method(layout_element, "set_ignoreLayout", 1),
            "LayoutElement.set_ignoreLayout(1)",
        )?,

        layout_force_rebuild: need(
            r.method(layout_rebuilder, "ForceRebuildLayoutImmediate", 1),
            "LayoutRebuilder.ForceRebuildLayoutImmediate(1)",
        )?,

        sr_get_content: need(
            r.method(scroll_rect, "get_content", 0),
            "ScrollRect.get_content(0)",
        )?,
        sr_get_view_rect: need(
            r.method(scroll_rect, "get_viewRect", 0),
            "ScrollRect.get_viewRect(0)",
        )?,
        sr_set_v_norm_pos: need(
            r.method(scroll_rect, "set_verticalNormalizedPosition", 1),
            "ScrollRect.set_verticalNormalizedPosition(1)",
        )?,
    })
}

pub fn init() -> bool {
    if let Some(h) = HANDLES.get() {
        return h.is_some();
    }
    let r = il2cpp::resolver();
    let resolved = (|| {
        let unity_obj = il2cpp::class_in(r, &CORE_IMAGES, CORE_NS, "Object")?;
        let game_object = il2cpp::class_in(r, &CORE_IMAGES, CORE_NS, "GameObject")?;
        let component = il2cpp::class_in(r, &CORE_IMAGES, CORE_NS, "Component")?;
        let transform = il2cpp::class_in(r, &CORE_IMAGES, CORE_NS, "Transform")?;
        let rect_transform = il2cpp::class_in(r, &CORE_IMAGES, CORE_NS, "RectTransform")?;
        let renderer = il2cpp::class_in(r, &CORE_IMAGES, CORE_NS, "Renderer")?;
        let graphic = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "Graphic")?;
        let ui_text = il2cpp::class_in(r, &UI_IMAGES, UI_NS, "Text")?;
        let text_common = il2cpp::class_in(r, &UMA_IMAGES, UMA_NS, "TextCommon")?;

        let rect_transform_type = il2cpp::type_object(rect_transform, "UnityEngine.RectTransform")?;
        let text_type = il2cpp::type_object(ui_text, "UnityEngine.UI.Text")?;
        let renderer_type = il2cpp::type_object(renderer, "UnityEngine.Renderer")?;
        let text_common_type = il2cpp::type_object(text_common, "Gallop.TextCommon")?;

        Some(Handles {
            game_object_class: game_object,
            rect_transform_type,
            text_type,
            renderer_type,
            text_common_type,

            find_object_of_type: need(
                r.method(unity_obj, "FindObjectOfType", 1),
                "Object.FindObjectOfType(1)",
            )?,
            go_ctor: need(r.method(game_object, ".ctor", 1), "GameObject..ctor(1)")?,
            go_add_component: need(
                r.method(game_object, "AddComponent", 1),
                "GameObject.AddComponent(1)",
            )?,
            go_get_component: need(
                r.method(game_object, "GetComponent", 1),
                "GameObject.GetComponent(1)",
            )?,
            go_get_components_internal: need(
                r.method(game_object, "GetComponentsInternal", 6),
                "GameObject.GetComponentsInternal(6)",
            )?,
            go_get_transform: need(
                r.method(game_object, "get_transform", 0),
                "GameObject.get_transform(0)",
            )?,
            go_get_layer: need(
                r.method(game_object, "get_layer", 0),
                "GameObject.get_layer(0)",
            )?,
            go_set_layer: need(
                r.method(game_object, "set_layer", 1),
                "GameObject.set_layer(1)",
            )?,
            go_set_active: need(
                r.method(game_object, "SetActive", 1),
                "GameObject.SetActive(1)",
            )?,

            comp_get_transform: need(
                r.method(component, "get_transform", 0),
                "Component.get_transform(0)",
            )?,
            comp_get_game_object: need(
                r.method(component, "get_gameObject", 0),
                "Component.get_gameObject(0)",
            )?,
            comp_get_component: need(
                r.method(component, "GetComponent", 1),
                "Component.GetComponent(1)",
            )?,

            tf_find: need(r.method(transform, "Find", 1), "Transform.Find(1)")?,
            tf_set_parent: need(
                r.method(transform, "SetParent", 2),
                "Transform.SetParent(2)",
            )?,
            tf_set_local_scale: need(
                r.method(transform, "set_localScale_Injected", 1),
                "Transform.set_localScale_Injected(1)",
            )?,
            tf_inverse_transform_point: need(
                r.method(transform, "InverseTransformPoint_Injected", 2),
                "Transform.InverseTransformPoint_Injected(2)",
            )?,

            rt_get_rect: need(
                r.method(rect_transform, "get_rect_Injected", 1),
                "RectTransform.get_rect_Injected(1)",
            )?,
            rt_get_anchored_pos: need(
                r.method(rect_transform, "get_anchoredPosition_Injected", 1),
                "RectTransform.get_anchoredPosition_Injected(1)",
            )?,
            rt_set_anchor_min: need(
                r.method(rect_transform, "set_anchorMin_Injected", 1),
                "RectTransform.set_anchorMin_Injected(1)",
            )?,
            rt_set_anchor_max: need(
                r.method(rect_transform, "set_anchorMax_Injected", 1),
                "RectTransform.set_anchorMax_Injected(1)",
            )?,
            rt_set_pivot: need(
                r.method(rect_transform, "set_pivot_Injected", 1),
                "RectTransform.set_pivot_Injected(1)",
            )?,
            rt_set_anchored_pos: need(
                r.method(rect_transform, "set_anchoredPosition_Injected", 1),
                "RectTransform.set_anchoredPosition_Injected(1)",
            )?,
            rt_set_size_delta: need(
                r.method(rect_transform, "set_sizeDelta_Injected", 1),
                "RectTransform.set_sizeDelta_Injected(1)",
            )?,

            renderer_get_enabled: need(
                r.method(renderer, "get_enabled", 0),
                "Renderer.get_enabled(0)",
            )?,
            renderer_get_bounds: need(
                r.method(renderer, "get_bounds_Injected", 1),
                "Renderer.get_bounds_Injected(1)",
            )?,
            renderer_get_sorting_layer_id: r.method(renderer, "get_sortingLayerID", 0),
            renderer_get_sorting_order: r.method(renderer, "get_sortingOrder", 0),

            text_get_font: need(r.method(ui_text, "get_font", 0), "Text.get_font(0)")?,
            text_set_font: need(r.method(ui_text, "set_font", 1), "Text.set_font(1)")?,
            text_assign_default_font: need(
                r.method(ui_text, "AssignDefaultFont", 0),
                "Text.AssignDefaultFont(0)",
            )?,
            text_get_text: need(r.method(ui_text, "get_text", 0), "Text.get_text(0)")?,
            text_set_text: need(r.method(ui_text, "set_text", 1), "Text.set_text(1)")?,
            text_set_font_size: need(r.method(ui_text, "set_fontSize", 1), "Text.set_fontSize(1)")?,
            text_set_font_style: need(
                r.method(ui_text, "set_fontStyle", 1),
                "Text.set_fontStyle(1)",
            )?,
            text_set_alignment: need(
                r.method(ui_text, "set_alignment", 1),
                "Text.set_alignment(1)",
            )?,
            text_set_h_overflow: need(
                r.method(ui_text, "set_horizontalOverflow", 1),
                "Text.set_horizontalOverflow(1)",
            )?,
            text_set_v_overflow: need(
                r.method(ui_text, "set_verticalOverflow", 1),
                "Text.set_verticalOverflow(1)",
            )?,
            text_set_rich_text: need(
                r.method(ui_text, "set_supportRichText", 1),
                "Text.set_supportRichText(1)",
            )?,

            graphic_set_raycast_target: need(
                r.method(graphic, "set_raycastTarget", 1),
                "Graphic.set_raycastTarget(1)",
            )?,
            graphic_set_all_dirty: need(
                r.method(graphic, "SetAllDirty", 0),
                "Graphic.SetAllDirty(0)",
            )?,
            graphic_color_field: need(r.field_of(graphic, "m_Color"), "Graphic.m_Color")?,

            outline: init_outline(r),
            shadow: init_shadow(r),
            canvas: init_canvas(r),
            panel: init_panel(r, unity_obj, component, transform, ui_text),
        })
    })();

    let ok = resolved.is_some();
    let _ = HANDLES.set(resolved);
    if ok {
        api::log_info("ui_text helper ready");
    } else {
        api::log_warn("ui_text helper unavailable; UI overlays disabled");
    }
    ok
}

pub unsafe fn component_transform(component: Ptr) -> Ptr {
    let Some(h) = handles() else {
        return std::ptr::null_mut();
    };
    if component.is_null() {
        return std::ptr::null_mut();
    }
    let f: GetPtrFn = std::mem::transmute(h.comp_get_transform);
    f(component, std::ptr::null_mut())
}

unsafe fn component_game_object(h: &Handles, component: Ptr) -> Ptr {
    if component.is_null() {
        return std::ptr::null_mut();
    }
    let f: GetPtrFn = std::mem::transmute(h.comp_get_game_object);
    f(component, std::ptr::null_mut())
}

unsafe fn find_child(h: &Handles, parent_transform: Ptr, child_name: &str) -> Ptr {
    if parent_transform.is_null() {
        return std::ptr::null_mut();
    }
    let name_str = il2cpp::new_string(child_name);
    if name_str.is_null() {
        return std::ptr::null_mut();
    }
    let f: FindTransformFn = std::mem::transmute(h.tf_find);
    f(parent_transform, name_str, std::ptr::null_mut())
}

unsafe fn assign_game_font(h: &Handles, text_comp: Ptr) {
    if text_comp.is_null() {
        return;
    }
    let get_font: GetPtrFn = std::mem::transmute(h.text_get_font);
    if !get_font(text_comp, std::ptr::null_mut()).is_null() {
        return;
    }
    let find_obj: FindObjectOfTypeFn = std::mem::transmute(h.find_object_of_type);
    let sample_tc = find_obj(h.text_common_type, std::ptr::null_mut());
    if !sample_tc.is_null() {
        let font = get_font(sample_tc, std::ptr::null_mut());
        if !font.is_null() {
            let set_font: SetPtrFn = std::mem::transmute(h.text_set_font);
            set_font(text_comp, font, std::ptr::null_mut());
            return;
        }
    }
    let assign_default: NoArgVoidFn = std::mem::transmute(h.text_assign_default_font);
    assign_default(text_comp, std::ptr::null_mut());
}

unsafe fn apply_outline(h: &Handles, go: Ptr, color: [f32; 4], distance: [f32; 2]) {
    let Some(oh) = &h.outline else { return };
    let get_comp: GetComponentFn = std::mem::transmute(h.go_get_component);
    let mut outline = get_comp(go, oh.outline_type, std::ptr::null_mut());
    if outline.is_null() {
        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        outline = add_comp(go, oh.outline_type, std::ptr::null_mut());
    }
    if outline.is_null() {
        return;
    }
    let r = il2cpp::resolver();
    il2cpp::write_field(r, outline, oh.effect_color_field, color);
    il2cpp::write_field(r, outline, oh.effect_distance_field, distance);
}

unsafe fn apply_shadow(h: &Handles, go: Ptr, color: Option<[f32; 4]>, distance: [f32; 2]) {
    let Some(color) = color else { return };
    let Some(sh) = &h.shadow else { return };
    let get_comps: GetComponentsInternalFn = std::mem::transmute(h.go_get_components_internal);
    let arr = get_comps(
        go,
        sh.shadow_type,
        1,
        0,
        1,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let mut shadow = il2cpp::read_ptr_array(arr)
        .into_iter()
        .find(|&c| !c.is_null() && il2cpp::object_class(c) == sh.shadow_class)
        .unwrap_or(std::ptr::null_mut());
    if shadow.is_null() {
        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        shadow = add_comp(go, sh.shadow_type, std::ptr::null_mut());
    }
    if shadow.is_null() {
        return;
    }
    let r = il2cpp::resolver();
    il2cpp::write_field(r, shadow, sh.effect_color_field, color);
    il2cpp::write_field(r, shadow, sh.effect_distance_field, distance);
}

/// Create or update a `UnityEngine.UI.Text` label child under `parent_component`.
pub unsafe fn upsert_label(parent_component: Ptr, spec: &LabelSpec) -> bool {
    let Some(h) = handles() else { return false };
    if parent_component.is_null() {
        return false;
    }

    let parent_tf = component_transform(parent_component);
    let parent_go = component_game_object(h, parent_component);
    if parent_tf.is_null() || parent_go.is_null() {
        return false;
    }

    let get_layer: GetI32Fn = std::mem::transmute(h.go_get_layer);
    let set_layer: SetI32Fn = std::mem::transmute(h.go_set_layer);
    let parent_layer = get_layer(parent_go, std::ptr::null_mut());

    let existing_tf = find_child(h, parent_tf, spec.child_name);
    let (go, rt, text_comp) = if existing_tf.is_null() {
        let go = il2cpp::object_new(h.game_object_class);
        if go.is_null() {
            return false;
        }
        let name_str = il2cpp::new_string(spec.child_name);
        if name_str.is_null() {
            return false;
        }
        let ctor: GameObjectCtorFn = std::mem::transmute(h.go_ctor);
        ctor(go, name_str, std::ptr::null_mut());
        set_layer(go, parent_layer, std::ptr::null_mut());

        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        let rt = add_comp(go, h.rect_transform_type, std::ptr::null_mut());
        if rt.is_null() {
            return false;
        }

        let go_get_tf: GetPtrFn = std::mem::transmute(h.go_get_transform);
        let go_tf = go_get_tf(go, std::ptr::null_mut());
        if !go_tf.is_null() {
            let set_parent: SetParentFn = std::mem::transmute(h.tf_set_parent);
            set_parent(go_tf, parent_tf, 0, std::ptr::null_mut());
            let set_scale: SetVec3PtrFn = std::mem::transmute(h.tf_set_local_scale);
            let unit_scale = [1.0f32, 1.0, 1.0];
            set_scale(go_tf, &unit_scale, std::ptr::null_mut());
        }

        let text_comp = add_comp(go, h.text_type, std::ptr::null_mut());
        if text_comp.is_null() {
            return false;
        }
        assign_game_font(h, text_comp);

        let set_raycast: SetBoolFn = std::mem::transmute(h.graphic_set_raycast_target);
        set_raycast(text_comp, 0, std::ptr::null_mut());
        let set_h_over: SetI32Fn = std::mem::transmute(h.text_set_h_overflow);
        set_h_over(text_comp, OVERFLOW_MODE, std::ptr::null_mut());
        let set_v_over: SetI32Fn = std::mem::transmute(h.text_set_v_overflow);
        set_v_over(text_comp, OVERFLOW_MODE, std::ptr::null_mut());

        apply_outline(h, go, spec.outline_color, spec.outline_distance);
        apply_shadow(h, go, spec.shadow_color, [1.5, -2.0]);
        (go, rt, text_comp)
    } else {
        let go = component_game_object(h, existing_tf);
        if go.is_null() {
            return false;
        }
        set_layer(go, parent_layer, std::ptr::null_mut());
        let get_comp: GetComponentFn = std::mem::transmute(h.go_get_component);
        let rt = get_comp(go, h.rect_transform_type, std::ptr::null_mut());
        let text_comp = get_comp(go, h.text_type, std::ptr::null_mut());
        if rt.is_null() || text_comp.is_null() {
            return false;
        }
        assign_game_font(h, text_comp);
        apply_outline(h, go, spec.outline_color, spec.outline_distance);
        apply_shadow(h, go, spec.shadow_color, [1.5, -2.0]);
        (go, rt, text_comp)
    };

    let center_anchor = [0.5f32, 0.5];
    let set_anchor_min: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchor_min);
    let set_anchor_max: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchor_max);
    let set_pivot: SetVec2PtrFn = std::mem::transmute(h.rt_set_pivot);
    let set_size_delta: SetVec2PtrFn = std::mem::transmute(h.rt_set_size_delta);
    let set_anchored_pos: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchored_pos);

    let anchored =
        local_pos_to_anchored(get_component_rect(parent_component), spec.anchored_position);

    set_anchor_min(rt, &center_anchor, std::ptr::null_mut());
    set_anchor_max(rt, &center_anchor, std::ptr::null_mut());
    set_pivot(rt, &spec.pivot, std::ptr::null_mut());
    set_size_delta(rt, &spec.size_delta, std::ptr::null_mut());
    set_anchored_pos(rt, &anchored, std::ptr::null_mut());

    let set_font_size: SetI32Fn = std::mem::transmute(h.text_set_font_size);
    set_font_size(text_comp, spec.font_size, std::ptr::null_mut());
    let set_font_style: SetI32Fn = std::mem::transmute(h.text_set_font_style);
    set_font_style(
        text_comp,
        if spec.bold {
            FONT_STYLE_BOLD
        } else {
            FONT_STYLE_NORMAL
        },
        std::ptr::null_mut(),
    );
    let set_alignment: SetI32Fn = std::mem::transmute(h.text_set_alignment);
    set_alignment(text_comp, spec.alignment, std::ptr::null_mut());
    let set_rich: SetBoolFn = std::mem::transmute(h.text_set_rich_text);
    set_rich(text_comp, u8::from(spec.rich_text), std::ptr::null_mut());

    il2cpp::write_field(
        il2cpp::resolver(),
        text_comp,
        h.graphic_color_field,
        spec.color,
    );

    let text_str = il2cpp::new_string(spec.text);
    if !text_str.is_null() {
        let set_text: SetPtrFn = std::mem::transmute(h.text_set_text);
        set_text(text_comp, text_str, std::ptr::null_mut());
    }

    let set_all_dirty: NoArgVoidFn = std::mem::transmute(h.graphic_set_all_dirty);
    set_all_dirty(text_comp, std::ptr::null_mut());

    let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
    set_active(go, 1, std::ptr::null_mut());
    true
}

/// Hide an existing label without allocating if it does not exist.
pub unsafe fn hide_label(parent_component: Ptr, child_name: &str) {
    let Some(h) = handles() else { return };
    if parent_component.is_null() {
        return;
    }
    let parent_tf = component_transform(parent_component);
    let existing_tf = find_child(h, parent_tf, child_name);
    if existing_tf.is_null() {
        return;
    }
    let go = component_game_object(h, existing_tf);
    if !go.is_null() {
        let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
        set_active(go, 0, std::ptr::null_mut());
    }
}

/// Convert coordinates in `parent_component`'s local space (origin = parent pivot)
/// into `anchoredPosition` relative to a centered child anchor (`[0.5, 0.5]`), whose
/// origin sits at the center of `parent_rect` (`[x + w/2, y + h/2]`).
pub fn local_pos_to_anchored(parent_rect: Option<[f32; 4]>, local_pos: [f32; 2]) -> [f32; 2] {
    match parent_rect {
        Some(r) if r.iter().all(|v| v.is_finite()) => [
            local_pos[0] - (r[0] + r[2] * 0.5),
            local_pos[1] - (r[1] + r[3] * 0.5),
        ],
        _ => local_pos,
    }
}

/// Read `RectTransform.rect` (`[x, y, width, height]`) from `component`, if it has one.
pub unsafe fn get_component_rect(component: Ptr) -> Option<[f32; 4]> {
    let h = handles()?;
    if component.is_null() {
        return None;
    }
    let get_comp: GetComponentFn = std::mem::transmute(h.comp_get_component);
    let rt = get_comp(component, h.rect_transform_type, std::ptr::null_mut());
    if rt.is_null() {
        return None;
    }
    let get_rect: GetRectInjectedFn = std::mem::transmute(h.rt_get_rect);
    let mut rect = [0.0f32; 4];
    get_rect(rt, &mut rect, std::ptr::null_mut());
    if rect.iter().all(|v| v.is_finite()) && rect[2] > 0.0 && rect[3] > 0.0 {
        Some(rect)
    } else {
        None
    }
}

/// Shift `component`'s `RectTransform.anchoredPosition.x` by `delta_x`.
pub unsafe fn shift_component_anchored_x(component: Ptr, delta_x: f32) -> bool {
    let Some(h) = handles() else { return false };
    if component.is_null() || !delta_x.is_finite() {
        return false;
    }
    let get_comp: GetComponentFn = std::mem::transmute(h.comp_get_component);
    let rt = get_comp(component, h.rect_transform_type, std::ptr::null_mut());
    if rt.is_null() {
        return false;
    }
    let get_pos: GetVec2InjectedFn = std::mem::transmute(h.rt_get_anchored_pos);
    let mut pos = [0.0f32; 2];
    get_pos(rt, &mut pos, std::ptr::null_mut());
    if !pos[0].is_finite() || !pos[1].is_finite() {
        return false;
    }
    pos[0] += delta_x;
    let set_pos: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchored_pos);
    set_pos(rt, &pos, std::ptr::null_mut());
    true
}

/// Reposition an already-created label without changing its text or active state.
pub unsafe fn reposition_existing_label(
    parent_component: Ptr,
    child_name: &str,
    anchored_position: [f32; 2],
) -> bool {
    let Some(h) = handles() else { return false };
    if parent_component.is_null() {
        return false;
    }
    let parent_tf = component_transform(parent_component);
    let existing_tf = find_child(h, parent_tf, child_name);
    if existing_tf.is_null() {
        return false;
    }
    let go = component_game_object(h, existing_tf);
    if go.is_null() {
        return false;
    }
    let get_comp: GetComponentFn = std::mem::transmute(h.go_get_component);
    let rt = get_comp(go, h.rect_transform_type, std::ptr::null_mut());
    if rt.is_null() {
        return false;
    }
    let anchored = local_pos_to_anchored(get_component_rect(parent_component), anchored_position);
    let set_anchored_pos: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchored_pos);
    set_anchored_pos(rt, &anchored, std::ptr::null_mut());
    true
}

/// Measure `(sorting_layer_id, sorting_order)` of the top-most enabled `Renderer` under `root_component`.
pub unsafe fn measure_renderer_sorting(root_component: Ptr) -> Option<(i32, i32)> {
    let h = handles()?;
    let get_layer_id = h.renderer_get_sorting_layer_id?;
    let get_order = h.renderer_get_sorting_order?;
    if root_component.is_null() {
        return None;
    }
    let root_go = component_game_object(h, root_component);
    if root_go.is_null() {
        return None;
    }
    let get_comps: GetComponentsInternalFn = std::mem::transmute(h.go_get_components_internal);
    let arr = get_comps(
        root_go,
        h.renderer_type,
        1,
        1,
        0,
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let renderers = il2cpp::read_ptr_array(arr);
    let get_enabled: GetBoolFn = std::mem::transmute(h.renderer_get_enabled);
    let get_layer_id: GetI32Fn = std::mem::transmute(get_layer_id);
    let get_order: GetI32Fn = std::mem::transmute(get_order);

    let mut top: Option<(i32, i32)> = None;
    for r in renderers {
        if r.is_null() || get_enabled(r, std::ptr::null_mut()) == 0 {
            continue;
        }
        let layer_id = get_layer_id(r, std::ptr::null_mut());
        let order = get_order(r, std::ptr::null_mut());
        if top.is_none_or(|(_, best)| order > best) {
            top = Some((layer_id, order));
        }
    }
    top
}

/// Attach or update a nested `UnityEngine.Canvas` with `overrideSorting` on a label child
/// so it renders cleanly above sibling `Renderer` / `FlashPlayer` meshes.
pub unsafe fn set_label_sorting(
    parent_component: Ptr,
    child_name: &str,
    sorting_layer_id: Option<i32>,
    sorting_order: i32,
) -> bool {
    let Some(h) = handles() else { return false };
    let Some(ch) = h.canvas.as_ref() else {
        return false;
    };
    if parent_component.is_null() {
        return false;
    }
    let parent_tf = component_transform(parent_component);
    let existing_tf = find_child(h, parent_tf, child_name);
    if existing_tf.is_null() {
        return false;
    }
    let go = component_game_object(h, existing_tf);
    if go.is_null() {
        return false;
    }
    let get_comp: GetComponentFn = std::mem::transmute(h.go_get_component);
    let mut canvas = get_comp(go, ch.canvas_type, std::ptr::null_mut());
    if canvas.is_null() {
        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        canvas = add_comp(go, ch.canvas_type, std::ptr::null_mut());
    }
    if canvas.is_null() {
        return false;
    }
    let set_override: SetBoolFn = std::mem::transmute(ch.set_override_sorting);
    let set_layer_id: SetI32Fn = std::mem::transmute(ch.set_sorting_layer_id);
    let set_order: SetI32Fn = std::mem::transmute(ch.set_sorting_order);
    set_override(canvas, 1, std::ptr::null_mut());
    if let Some(layer_id) = sorting_layer_id {
        set_layer_id(canvas, layer_id, std::ptr::null_mut());
    }
    set_order(canvas, sorting_order, std::ptr::null_mut());
    true
}

/// Measure the local-space XY bounds of enabled renderers under `root_component`,
/// projected into `reference_transform`'s local space (with `RectTransform.rect` fallback).
pub unsafe fn measure_local_bounds(
    root_component: Ptr,
    reference_transform: Ptr,
) -> Option<LocalBounds> {
    let h = handles()?;
    if root_component.is_null() || reference_transform.is_null() {
        return None;
    }

    let root_go = component_game_object(h, root_component);
    if !root_go.is_null() {
        let get_comps: GetComponentsInternalFn = std::mem::transmute(h.go_get_components_internal);
        let arr = get_comps(
            root_go,
            h.renderer_type,
            1, // useSearchTypeAsArrayReturnType
            1, // recursive
            0, // includeInactive
            0, // reverse
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        let renderers = il2cpp::read_ptr_array(arr);
        let get_enabled: GetBoolFn = std::mem::transmute(h.renderer_get_enabled);
        let get_bounds: GetBoundsInjectedFn = std::mem::transmute(h.renderer_get_bounds);
        let inv_point: InverseTransformPointFn = std::mem::transmute(h.tf_inverse_transform_point);

        let mut acc: Option<LocalBounds> = None;
        for r in renderers {
            if r.is_null() || get_enabled(r, std::ptr::null_mut()) == 0 {
                continue;
            }
            let mut b = Bounds::default();
            get_bounds(r, &mut b, std::ptr::null_mut());
            if !b.center.iter().all(|v| v.is_finite())
                || !b.extents.iter().all(|v| v.is_finite())
                || (b.extents[0] <= 0.001 && b.extents[1] <= 0.001)
            {
                continue;
            }
            let corners = [
                [
                    b.center[0] - b.extents[0],
                    b.center[1] - b.extents[1],
                    b.center[2],
                ],
                [
                    b.center[0] + b.extents[0],
                    b.center[1] - b.extents[1],
                    b.center[2],
                ],
                [
                    b.center[0] - b.extents[0],
                    b.center[1] + b.extents[1],
                    b.center[2],
                ],
                [
                    b.center[0] + b.extents[0],
                    b.center[1] + b.extents[1],
                    b.center[2],
                ],
            ];
            for world_pt in corners {
                let mut local_pt = [0.0f32; 3];
                inv_point(
                    reference_transform,
                    &world_pt,
                    &mut local_pt,
                    std::ptr::null_mut(),
                );
                if local_pt[0].is_finite() && local_pt[1].is_finite() {
                    acc = Some(match acc {
                        None => LocalBounds {
                            min_x: local_pt[0],
                            max_x: local_pt[0],
                            min_y: local_pt[1],
                            max_y: local_pt[1],
                        },
                        Some(cur) => LocalBounds {
                            min_x: cur.min_x.min(local_pt[0]),
                            max_x: cur.max_x.max(local_pt[0]),
                            min_y: cur.min_y.min(local_pt[1]),
                            max_y: cur.max_y.max(local_pt[1]),
                        },
                    });
                }
            }
        }
        if let Some(bounds) = acc.filter(LocalBounds::is_valid) {
            return Some(bounds);
        }
    }

    // Fallback to RectTransform.rect only if the root actually carries a RectTransform.
    let get_comp: GetComponentFn = std::mem::transmute(h.comp_get_component);
    let rt = get_comp(root_component, h.rect_transform_type, std::ptr::null_mut());
    if !rt.is_null() {
        let get_rect: GetRectInjectedFn = std::mem::transmute(h.rt_get_rect);
        let mut rect = [0.0f32; 4]; // [x, y, width, height]
        get_rect(rt, &mut rect, std::ptr::null_mut());
        let bounds = LocalBounds {
            min_x: rect[0],
            max_x: rect[0] + rect[2],
            min_y: rect[1],
            max_y: rect[1] + rect[3],
        };
        if bounds.is_valid() {
            return Some(bounds);
        }
    }

    None
}

unsafe fn new_ui_child(
    h: &Handles,
    parent_tf: Ptr,
    parent_layer: i32,
    name: &str,
) -> Option<(Ptr, Ptr)> {
    let go = il2cpp::object_new(h.game_object_class);
    if go.is_null() {
        return None;
    }
    let name_str = il2cpp::new_string(name);
    if name_str.is_null() {
        return None;
    }
    let ctor: GameObjectCtorFn = std::mem::transmute(h.go_ctor);
    ctor(go, name_str, std::ptr::null_mut());
    let set_layer: SetI32Fn = std::mem::transmute(h.go_set_layer);
    set_layer(go, parent_layer, std::ptr::null_mut());

    let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
    let rt = add_comp(go, h.rect_transform_type, std::ptr::null_mut());
    if rt.is_null() {
        return None;
    }

    let go_get_tf: GetPtrFn = std::mem::transmute(h.go_get_transform);
    let go_tf = go_get_tf(go, std::ptr::null_mut());
    if !go_tf.is_null() {
        let set_parent: SetParentFn = std::mem::transmute(h.tf_set_parent);
        set_parent(go_tf, parent_tf, 0, std::ptr::null_mut());
        let set_scale: SetVec3PtrFn = std::mem::transmute(h.tf_set_local_scale);
        let unit_scale = [1.0f32, 1.0, 1.0];
        set_scale(go_tf, &unit_scale, std::ptr::null_mut());
    }
    Some((go, rt))
}

unsafe fn set_top_left_rect(h: &Handles, rt: Ptr, x: f32, y: f32, w: f32, h_val: f32) {
    let top_left = [0.0f32, 1.0];
    let set_anchor_min: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchor_min);
    let set_anchor_max: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchor_max);
    let set_pivot: SetVec2PtrFn = std::mem::transmute(h.rt_set_pivot);
    let set_size_delta: SetVec2PtrFn = std::mem::transmute(h.rt_set_size_delta);
    let set_anchored_pos: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchored_pos);

    set_anchor_min(rt, &top_left, std::ptr::null_mut());
    set_anchor_max(rt, &top_left, std::ptr::null_mut());
    set_pivot(rt, &top_left, std::ptr::null_mut());
    let size = [w, h_val];
    let pos = [x, -y];
    set_size_delta(rt, &size, std::ptr::null_mut());
    set_anchored_pos(rt, &pos, std::ptr::null_mut());
}

pub unsafe fn set_component_active(component: Ptr, active: bool) {
    let Some(h) = handles() else { return };
    if component.is_null() {
        return;
    }
    let go = component_game_object(h, component);
    if !go.is_null() {
        let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
        set_active(go, u8::from(active), std::ptr::null_mut());
    }
}

pub unsafe fn get_rect_raw(rect_transform: Ptr) -> Option<[f32; 4]> {
    let h = handles()?;
    if rect_transform.is_null() {
        return None;
    }
    let get_rect: GetRectInjectedFn = std::mem::transmute(h.rt_get_rect);
    let mut rect = [0.0f32; 4];
    get_rect(rect_transform, &mut rect, std::ptr::null_mut());
    if rect.iter().all(|v| v.is_finite()) {
        Some(rect)
    } else {
        None
    }
}

pub unsafe fn get_rect_size(rect_transform: Ptr) -> Option<[f32; 2]> {
    let rect = get_rect_raw(rect_transform)?;
    if rect[2] > 1.0 && rect[3] > 1.0 {
        Some([rect[2], rect[3]])
    } else {
        None
    }
}

pub unsafe fn find_parent_scroll_rect(component: Ptr) -> Ptr {
    let Some(h) = handles() else {
        return std::ptr::null_mut();
    };
    let Some(p) = &h.panel else {
        return std::ptr::null_mut();
    };
    if component.is_null() {
        return std::ptr::null_mut();
    }
    let f: GetComponentInParentFn = std::mem::transmute(p.comp_get_in_parent);
    f(component, p.scroll_rect_type, 1, std::ptr::null_mut())
}

pub unsafe fn scroll_rect_viewport_size(scroll_rect: Ptr) -> Option<[f32; 2]> {
    let h = handles()?;
    let p = h.panel.as_ref()?;
    if scroll_rect.is_null() {
        return None;
    }
    let get_view: GetPtrFn = std::mem::transmute(p.sr_get_view_rect);
    let view_rt = get_view(scroll_rect, std::ptr::null_mut());
    get_rect_size(view_rt)
}

pub unsafe fn scroll_rect_content(scroll_rect: Ptr) -> Ptr {
    let Some(h) = handles() else {
        return std::ptr::null_mut();
    };
    let Some(p) = &h.panel else {
        return std::ptr::null_mut();
    };
    if scroll_rect.is_null() {
        return std::ptr::null_mut();
    }
    let get_content: GetPtrFn = std::mem::transmute(p.sr_get_content);
    get_content(scroll_rect, std::ptr::null_mut())
}

pub unsafe fn scroll_rect_reset_top(scroll_rect: Ptr) {
    let Some(h) = handles() else { return };
    let Some(p) = &h.panel else { return };
    if scroll_rect.is_null() {
        return;
    }
    let set_pos: SetF32Fn = std::mem::transmute(p.sr_set_v_norm_pos);
    set_pos(scroll_rect, 1.0, std::ptr::null_mut());
}

pub unsafe fn force_rebuild_layout(rect_transform: Ptr) {
    let Some(h) = handles() else { return };
    let Some(p) = &h.panel else { return };
    if rect_transform.is_null() {
        return;
    }
    let rebuild: StaticPtrVoidFn = std::mem::transmute(p.layout_force_rebuild);
    rebuild(rect_transform, std::ptr::null_mut());
}

/// Immediately deactivate and rename a child before queueing Unity's deferred `Destroy`,
/// so `Transform.Find(name)` in the same frame cannot pick up the dying GameObject.
pub unsafe fn remove_child_if_exists(parent_component: Ptr, child_name: &str) {
    let Some(h) = handles() else { return };
    let Some(p) = &h.panel else { return };
    if parent_component.is_null() {
        return;
    }
    let parent_tf = component_transform(parent_component);
    let existing_tf = find_child(h, parent_tf, child_name);
    if existing_tf.is_null() {
        return;
    }
    let go = component_game_object(h, existing_tf);
    if go.is_null() {
        return;
    }
    let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
    set_active(go, 0, std::ptr::null_mut());
    let old_name = format!("{child_name}_Old");
    let old_str = il2cpp::new_string(&old_name);
    if !old_str.is_null() {
        let set_name: SetPtrFn = std::mem::transmute(p.obj_set_name);
        set_name(go, old_str, std::ptr::null_mut());
    }
    let destroy: StaticPtrVoidFn = std::mem::transmute(p.obj_destroy);
    destroy(go, std::ptr::null_mut());
}

/// Create a fresh UI container child under `parent_component`, returning `(rt, layer)`.
pub unsafe fn create_panel_root(
    parent_component: Ptr,
    name: &str,
    w: f32,
    h_val: f32,
    add_layout_element: bool,
) -> Option<(Ptr, i32)> {
    let h = handles()?;
    let p = h.panel.as_ref()?;
    if parent_component.is_null() {
        return None;
    }
    remove_child_if_exists(parent_component, name);

    let parent_tf = component_transform(parent_component);
    let parent_go = component_game_object(h, parent_component);
    if parent_tf.is_null() || parent_go.is_null() {
        return None;
    }
    let get_layer: GetI32Fn = std::mem::transmute(h.go_get_layer);
    let layer = get_layer(parent_go, std::ptr::null_mut());

    let (go, rt) = new_ui_child(h, parent_tf, layer, name)?;
    let top_center = [0.5f32, 1.0];
    let set_anchor_min: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchor_min);
    let set_anchor_max: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchor_max);
    let set_pivot: SetVec2PtrFn = std::mem::transmute(h.rt_set_pivot);
    let set_size_delta: SetVec2PtrFn = std::mem::transmute(h.rt_set_size_delta);
    let set_anchored_pos: SetVec2PtrFn = std::mem::transmute(h.rt_set_anchored_pos);

    set_anchor_min(rt, &top_center, std::ptr::null_mut());
    set_anchor_max(rt, &top_center, std::ptr::null_mut());
    set_pivot(rt, &top_center, std::ptr::null_mut());
    let size = [w, h_val];
    let pos = [0.0f32, 0.0];
    set_size_delta(rt, &size, std::ptr::null_mut());
    set_anchored_pos(rt, &pos, std::ptr::null_mut());

    if add_layout_element {
        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        let le = add_comp(go, p.layout_element_type, std::ptr::null_mut());
        if !le.is_null() {
            let set_min_w: SetF32Fn = std::mem::transmute(p.le_set_min_width);
            let set_min_h: SetF32Fn = std::mem::transmute(p.le_set_min_height);
            let set_pref_w: SetF32Fn = std::mem::transmute(p.le_set_preferred_width);
            let set_pref_h: SetF32Fn = std::mem::transmute(p.le_set_preferred_height);
            set_min_w(le, w, std::ptr::null_mut());
            set_min_h(le, h_val, std::ptr::null_mut());
            set_pref_w(le, w, std::ptr::null_mut());
            set_pref_h(le, h_val, std::ptr::null_mut());
        }
    }

    let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
    set_active(go, 1, std::ptr::null_mut());
    Some((rt, layer))
}

pub unsafe fn transform_parent(transform: Ptr) -> Ptr {
    let Some(h) = handles() else {
        return std::ptr::null_mut();
    };
    let Some(p) = &h.panel else {
        return std::ptr::null_mut();
    };
    if transform.is_null() {
        return std::ptr::null_mut();
    }
    let get_parent: GetPtrFn = std::mem::transmute(p.tf_get_parent);
    get_parent(transform, std::ptr::null_mut())
}

pub unsafe fn text_get_string(text_comp: Ptr) -> Option<String> {
    let h = handles()?;
    if text_comp.is_null() {
        return None;
    }
    let get_text: GetPtrFn = std::mem::transmute(h.text_get_text);
    il2cpp::read_string(get_text(text_comp, std::ptr::null_mut()))
}

pub unsafe fn image_get_sprite(image_comp: Ptr) -> Ptr {
    let Some(h) = handles() else {
        return std::ptr::null_mut();
    };
    let Some(p) = &h.panel else {
        return std::ptr::null_mut();
    };
    if image_comp.is_null() {
        return std::ptr::null_mut();
    }
    let get_sprite: GetPtrFn = std::mem::transmute(p.img_get_sprite);
    get_sprite(image_comp, std::ptr::null_mut())
}

pub unsafe fn button_get_on_click(button_comp: Ptr) -> Ptr {
    let Some(h) = handles() else {
        return std::ptr::null_mut();
    };
    let Some(p) = &h.panel else {
        return std::ptr::null_mut();
    };
    if button_comp.is_null() {
        return std::ptr::null_mut();
    }
    let get_click: GetPtrFn = std::mem::transmute(p.btn_get_on_click);
    get_click(button_comp, std::ptr::null_mut())
}

pub unsafe fn set_component_layout_size(
    component: Ptr,
    min_w: f32,
    pref_w: f32,
    min_h: f32,
    pref_h: f32,
) -> bool {
    let Some(h) = handles() else { return false };
    let Some(p) = &h.panel else { return false };
    if component.is_null() {
        return false;
    }
    let go = component_game_object(h, component);
    if go.is_null() {
        return false;
    }
    let get_comp: GetComponentFn = std::mem::transmute(h.go_get_component);
    let mut le = get_comp(go, p.layout_element_type, std::ptr::null_mut());
    if le.is_null() {
        if min_h < 0.0 && pref_h < 0.0 {
            return true;
        }
        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        le = add_comp(go, p.layout_element_type, std::ptr::null_mut());
    }
    if le.is_null() {
        return false;
    }
    let set_min_w: SetF32Fn = std::mem::transmute(p.le_set_min_width);
    let set_pref_w: SetF32Fn = std::mem::transmute(p.le_set_preferred_width);
    let set_min_h: SetF32Fn = std::mem::transmute(p.le_set_min_height);
    let set_pref_h: SetF32Fn = std::mem::transmute(p.le_set_preferred_height);
    set_min_w(le, min_w, std::ptr::null_mut());
    set_pref_w(le, pref_w, std::ptr::null_mut());
    set_min_h(le, min_h, std::ptr::null_mut());
    set_pref_h(le, pref_h, std::ptr::null_mut());
    true
}

pub unsafe fn get_sibling_index(transform: Ptr) -> i32 {
    let Some(h) = handles() else { return -1 };
    let Some(p) = &h.panel else { return -1 };
    if transform.is_null() {
        return -1;
    }
    let f: GetI32Fn = std::mem::transmute(p.tf_get_sibling_index);
    f(transform, std::ptr::null_mut())
}

pub unsafe fn set_sibling_index(transform: Ptr, index: i32) {
    let Some(h) = handles() else { return };
    let Some(p) = &h.panel else { return };
    if transform.is_null() || index < 0 {
        return;
    }
    let f: SetI32Fn = std::mem::transmute(p.tf_set_sibling_index);
    f(transform, index, std::ptr::null_mut());
}

pub unsafe fn get_components_in_children(
    root_component: Ptr,
    type_obj: Ptr,
    include_inactive: bool,
) -> Vec<Ptr> {
    let Some(h) = handles() else {
        return Vec::new();
    };
    if root_component.is_null() || type_obj.is_null() {
        return Vec::new();
    }
    let root_go = component_game_object(h, root_component);
    if root_go.is_null() {
        return Vec::new();
    }
    let get_comps: GetComponentsInternalFn = std::mem::transmute(h.go_get_components_internal);
    let arr = get_comps(
        root_go,
        type_obj,
        1, // useSearchTypeAsArrayReturnType
        1, // recursive
        u8::from(include_inactive),
        0,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    il2cpp::read_ptr_array(arr)
}

pub unsafe fn set_component_ignore_layout(component: Ptr, ignore: bool) -> bool {
    let Some(h) = handles() else { return false };
    let Some(p) = &h.panel else { return false };
    if component.is_null() {
        return false;
    }
    let go = component_game_object(h, component);
    if go.is_null() {
        return false;
    }
    let get_comp: GetComponentFn = std::mem::transmute(h.go_get_component);
    let mut le = get_comp(go, p.layout_element_type, std::ptr::null_mut());
    if le.is_null() {
        if !ignore {
            return true;
        }
        let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
        le = add_comp(go, p.layout_element_type, std::ptr::null_mut());
    }
    if le.is_null() {
        return false;
    }
    let set_ignore: SetBoolFn = std::mem::transmute(p.le_set_ignore_layout);
    set_ignore(le, u8::from(ignore), std::ptr::null_mut());
    true
}

pub unsafe fn add_box(parent_rt: Ptr, parent_layer: i32, spec: &BoxSpec) -> bool {
    let Some(h) = handles() else { return false };
    let Some(p) = &h.panel else { return false };
    if parent_rt.is_null() {
        return false;
    }
    let Some((go, rt)) = new_ui_child(h, parent_rt, parent_layer, spec.name) else {
        return false;
    };
    set_top_left_rect(h, rt, spec.x, spec.y, spec.w, spec.h);

    let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
    let img = add_comp(go, p.image_type, std::ptr::null_mut());
    if img.is_null() {
        return false;
    }
    if !spec.sprite.is_null() {
        let set_sprite: SetPtrFn = std::mem::transmute(p.img_set_sprite);
        let set_type: SetI32Fn = std::mem::transmute(p.img_set_type);
        set_sprite(img, spec.sprite, std::ptr::null_mut());
        set_type(img, 1, std::ptr::null_mut()); // Image.Type.Sliced
    }
    let has_click = !spec.on_click.is_null();
    let set_raycast: SetBoolFn = std::mem::transmute(h.graphic_set_raycast_target);
    set_raycast(
        img,
        u8::from(spec.raycast_target || has_click),
        std::ptr::null_mut(),
    );
    il2cpp::write_field(il2cpp::resolver(), img, h.graphic_color_field, spec.color);
    let set_dirty: NoArgVoidFn = std::mem::transmute(h.graphic_set_all_dirty);
    set_dirty(img, std::ptr::null_mut());

    if has_click {
        let btn = add_comp(go, p.button_type, std::ptr::null_mut());
        if !btn.is_null() {
            let set_click: SetPtrFn = std::mem::transmute(p.btn_set_on_click);
            set_click(btn, spec.on_click, std::ptr::null_mut());
        }
    }

    let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
    set_active(go, 1, std::ptr::null_mut());
    true
}

pub unsafe fn add_fitted_text(parent_rt: Ptr, parent_layer: i32, spec: &FittedTextSpec) -> bool {
    let Some(h) = handles() else { return false };
    let Some(p) = &h.panel else { return false };
    if parent_rt.is_null() {
        return false;
    }
    let Some((go, rt)) = new_ui_child(h, parent_rt, parent_layer, spec.name) else {
        return false;
    };
    set_top_left_rect(h, rt, spec.x, spec.y, spec.w, spec.h);

    let add_comp: AddComponentFn = std::mem::transmute(h.go_add_component);
    let text_comp = add_comp(go, h.text_type, std::ptr::null_mut());
    if text_comp.is_null() {
        return false;
    }
    assign_game_font(h, text_comp);

    let set_raycast: SetBoolFn = std::mem::transmute(h.graphic_set_raycast_target);
    set_raycast(text_comp, 0, std::ptr::null_mut());
    let set_h_over: SetI32Fn = std::mem::transmute(h.text_set_h_overflow);
    set_h_over(
        text_comp,
        if spec.wrap_horizontal {
            HORIZONTAL_WRAP_WRAP
        } else {
            OVERFLOW_MODE
        },
        std::ptr::null_mut(),
    );
    let set_v_over: SetI32Fn = std::mem::transmute(h.text_set_v_overflow);
    set_v_over(
        text_comp,
        if spec.wrap_horizontal {
            VERTICAL_WRAP_TRUNCATE
        } else {
            OVERFLOW_MODE
        },
        std::ptr::null_mut(),
    );
    let set_rich: SetBoolFn = std::mem::transmute(h.text_set_rich_text);
    set_rich(text_comp, 0, std::ptr::null_mut());

    let set_font_size: SetI32Fn = std::mem::transmute(h.text_set_font_size);
    set_font_size(text_comp, spec.font_size, std::ptr::null_mut());
    let set_best_fit: SetBoolFn = std::mem::transmute(p.text_set_best_fit);
    set_best_fit(text_comp, u8::from(spec.best_fit), std::ptr::null_mut());
    if spec.best_fit {
        let set_min_sz: SetI32Fn = std::mem::transmute(p.text_set_min_size);
        let set_max_sz: SetI32Fn = std::mem::transmute(p.text_set_max_size);
        set_min_sz(
            text_comp,
            spec.min_font_size.min(spec.font_size),
            std::ptr::null_mut(),
        );
        set_max_sz(text_comp, spec.font_size, std::ptr::null_mut());
    }

    let set_font_style: SetI32Fn = std::mem::transmute(h.text_set_font_style);
    set_font_style(
        text_comp,
        if spec.bold {
            FONT_STYLE_BOLD
        } else {
            FONT_STYLE_NORMAL
        },
        std::ptr::null_mut(),
    );
    let set_alignment: SetI32Fn = std::mem::transmute(h.text_set_alignment);
    set_alignment(text_comp, spec.alignment, std::ptr::null_mut());

    if let Some(oc) = spec.outline_color {
        apply_outline(h, go, oc, [1.0, -1.0]);
    }

    il2cpp::write_field(
        il2cpp::resolver(),
        text_comp,
        h.graphic_color_field,
        spec.color,
    );
    let text_str = il2cpp::new_string(spec.text);
    if !text_str.is_null() {
        let set_text: SetPtrFn = std::mem::transmute(h.text_set_text);
        set_text(text_comp, text_str, std::ptr::null_mut());
    }

    let set_dirty: NoArgVoidFn = std::mem::transmute(h.graphic_set_all_dirty);
    set_dirty(text_comp, std::ptr::null_mut());
    let set_active: SetBoolFn = std::mem::transmute(h.go_set_active);
    set_active(go, 1, std::ptr::null_mut());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_bounds_geometry_computes_size_and_center() {
        let b = LocalBounds {
            min_x: -100.0,
            max_x: 140.0,
            min_y: -16.0,
            max_y: 24.0,
        };
        assert!(b.is_valid());
        assert_eq!(b.width(), 240.0);
        assert_eq!(b.height(), 40.0);
        assert_eq!(b.center_x(), 20.0);
        assert_eq!(b.center_y(), 4.0);
    }

    #[test]
    fn local_bounds_rejects_degenerate_and_non_finite_rects() {
        assert!(!LocalBounds {
            min_x: 0.0,
            max_x: 0.5,
            min_y: 0.0,
            max_y: 20.0,
        }
        .is_valid());
        assert!(!LocalBounds {
            min_x: 0.0,
            max_x: 2500.0,
            min_y: 0.0,
            max_y: 20.0,
        }
        .is_valid());
        assert!(!LocalBounds {
            min_x: f32::NAN,
            max_x: 100.0,
            min_y: 0.0,
            max_y: 20.0,
        }
        .is_valid());
    }

    #[test]
    fn local_pos_to_anchored_compensates_non_centered_parent_pivot() {
        // Centered pivot: rect center is (0, 0), so no shift.
        assert_eq!(
            local_pos_to_anchored(Some([-80.0, -40.0, 160.0, 80.0]), [24.0, -5.0]),
            [24.0, -5.0]
        );
        // Right-aligned pivot (rect x=-160, w=160 -> rect center at -80): adds +80.
        assert_eq!(
            local_pos_to_anchored(Some([-160.0, -40.0, 160.0, 80.0]), [-20.0, -40.0]),
            [60.0, -40.0]
        );
        assert_eq!(local_pos_to_anchored(None, [12.0, -3.0]), [12.0, -3.0]);
    }
}
