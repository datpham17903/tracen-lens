//! Pure sparks grouping, summary, and compact native-light multi-tier grid layout engine.
//! No FFI or Unity dependencies so all layout rules stay deterministic and unit-tested.

use crate::ui_text::{
    TEXT_ANCHOR_MIDDLE_CENTER, TEXT_ANCHOR_MIDDLE_LEFT, TEXT_ANCHOR_MIDDLE_RIGHT,
};
use std::collections::BTreeMap;

const OUTER_BG: [f32; 4] = [0.96, 0.97, 0.98, 0.98];
const SUMMARY_BG: [f32; 4] = [0.90, 0.97, 0.85, 1.0];
const SUMMARY_ACCENT: [f32; 4] = [0.44, 0.78, 0.18, 1.0];
const PARENT_CARD_BG: [f32; 4] = [0.92, 0.94, 0.96, 0.98];

const HEADER_LEGACY_1: [f32; 4] = [0.22, 0.62, 0.95, 1.0];
const HEADER_LEGACY_2: [f32; 4] = [0.90, 0.34, 0.58, 1.0];
const HEADER_DETAIL: [f32; 4] = [0.44, 0.78, 0.18, 1.0];

const GEN_ROW_BG: [f32; 4] = [0.96, 0.97, 0.98, 1.0];
const GEN_TAG_BG: [f32; 4] = [0.85, 0.83, 0.79, 1.0];

const BLUE_BG: [f32; 4] = [0.18, 0.65, 0.97, 1.0];
const PINK_BG: [f32; 4] = [0.94, 0.34, 0.62, 1.0];
const GREEN_BG: [f32; 4] = [0.45, 0.79, 0.18, 1.0];

const WHITE_SKILL_BG: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const WHITE_RACE_BG: [f32; 4] = [0.97, 0.96, 1.0, 1.0];
const WHITE_SCENARIO_BG: [f32; 4] = [0.94, 0.99, 0.96, 1.0];
const WHITE_MULTI_BG: [f32; 4] = [1.0, 0.95, 0.78, 1.0];

const TEXT_ON_COLOR: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const TEXT_DARK_BROWN: [f32; 4] = [0.28, 0.20, 0.15, 1.0];
const TEXT_DARK_MULTI: [f32; 4] = [0.25, 0.15, 0.06, 1.0];
const TEXT_GEN_TAG: [f32; 4] = [0.32, 0.22, 0.16, 1.0];
const TEXT_BADGE_SINGLE: [f32; 4] = [0.45, 0.42, 0.39, 1.0];
const TEXT_BADGE_MULTI: [f32; 4] = [0.84, 0.36, 0.04, 1.0];
const TEXT_OUTLINE_ON_COLOR: Option<[f32; 4]> = Some([0.12, 0.14, 0.18, 0.55]);

const SIDE_BY_SIDE_MIN_W: f32 = 1350.0;
const MIN_WHITE_CELL_W: f32 = 260.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SparkCategory {
    Blue,
    Pink,
    Green,
    WhiteSkill,
    WhiteRace,
    WhiteScenario,
    WhiteOther,
}

impl SparkCategory {
    pub fn from_factor_type(factor_type: i32) -> Option<Self> {
        match factor_type {
            1 => Some(Self::Blue),
            2 => Some(Self::Pink),
            3 => Some(Self::Green),
            4 => Some(Self::WhiteSkill),
            5 => Some(Self::WhiteRace),
            6 => Some(Self::WhiteScenario),
            7 => Some(Self::WhiteOther),
            _ => None,
        }
    }

    pub fn is_white(self) -> bool {
        matches!(
            self,
            Self::WhiteSkill | Self::WhiteRace | Self::WhiteScenario | Self::WhiteOther
        )
    }

    fn white_rank(self) -> u8 {
        match self {
            Self::WhiteSkill => 0,
            Self::WhiteRace => 1,
            Self::WhiteScenario => 2,
            Self::WhiteOther => 3,
            _ => 4,
        }
    }

    fn box_color(self, is_multi_gen: bool) -> [f32; 4] {
        match self {
            Self::Blue => BLUE_BG,
            Self::Pink => PINK_BG,
            Self::Green => GREEN_BG,
            Self::WhiteSkill => {
                if is_multi_gen {
                    WHITE_MULTI_BG
                } else {
                    WHITE_SKILL_BG
                }
            }
            Self::WhiteRace => {
                if is_multi_gen {
                    WHITE_MULTI_BG
                } else {
                    WHITE_RACE_BG
                }
            }
            Self::WhiteScenario | Self::WhiteOther => {
                if is_multi_gen {
                    WHITE_MULTI_BG
                } else {
                    WHITE_SCENARIO_BG
                }
            }
        }
    }

    fn visual_kind(self) -> BoxVisualKind {
        match self {
            Self::Blue => BoxVisualKind::BluePill,
            Self::Pink => BoxVisualKind::PinkPill,
            Self::Green => BoxVisualKind::GreenPill,
            Self::WhiteSkill | Self::WhiteRace | Self::WhiteScenario | Self::WhiteOther => {
                BoxVisualKind::WhitePill
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxVisualKind {
    Plain,
    WhitePill,
    BluePill,
    PinkPill,
    GreenPill,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickTarget {
    None,
    ParentHeader(usize),
    Spark {
        parent_idx: usize,
        factor_group_id: i32,
        category: SparkCategory,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawSpark {
    pub factor_group_id: i32,
    pub category: SparkCategory,
    pub name: String,
    pub rarity: i32,
}

#[derive(Debug, Clone, Default)]
pub struct ParentRawSparks {
    pub name: String,
    pub self_sparks: Vec<RawSpark>,
    pub gp1_name: String,
    pub gp1_sparks: Vec<RawSpark>,
    pub gp2_name: String,
    pub gp2_sparks: Vec<RawSpark>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupedSpark {
    pub factor_group_id: i32,
    pub category: SparkCategory,
    pub name: String,
    /// Stars per generation: `[Parent, GP1, GP2]`.
    pub stars: [i32; 3],
}

impl GroupedSpark {
    pub fn total_stars(&self) -> i32 {
        self.stars[0] + self.stars[1] + self.stars[2]
    }

    pub fn gen_count(&self) -> i32 {
        self.stars.iter().filter(|&&s| s > 0).count() as i32
    }

    /// Concise per-generation breakdown (`6★ 3/2/1`, `5★ 3/-/2`, `3/-/-`, `-/2/-`, `-/-/1`).
    pub fn badge_text(&self) -> String {
        let slot = |idx: usize| -> String {
            let s = self.stars[idx];
            if s > 0 {
                s.to_string()
            } else {
                "-".to_string()
            }
        };
        let breakdown = format!("{}/{}/{}", slot(0), slot(1), slot(2));
        if self.gen_count() >= 2 {
            format!("{}★ {}", self.total_stars(), breakdown)
        } else {
            breakdown
        }
    }
}

#[derive(Debug, Clone)]
pub struct GenCoreSparks {
    pub tag: &'static str,
    pub owner_name: String,
    pub sparks: Vec<RawSpark>,
}

#[derive(Debug, Clone)]
pub struct ParentSummary {
    pub name: String,
    pub gens: [GenCoreSparks; 3],
    pub blue_totals: Vec<GroupedSpark>,
    pub pink_totals: Vec<GroupedSpark>,
    pub whites: Vec<GroupedSpark>,
}

fn core_sort_key(cat: SparkCategory) -> u8 {
    match cat {
        SparkCategory::Blue => 0,
        SparkCategory::Pink => 1,
        SparkCategory::Green => 2,
        _ => 3,
    }
}

fn collect_core_sparks(raw: &[RawSpark]) -> Vec<RawSpark> {
    let mut cores: Vec<RawSpark> = raw
        .iter()
        .filter(|s| !s.category.is_white())
        .map(|s| RawSpark {
            factor_group_id: s.factor_group_id,
            category: s.category,
            name: s.name.clone(),
            rarity: s.rarity.max(0),
        })
        .collect();
    cores.sort_by(|a, b| {
        core_sort_key(a.category)
            .cmp(&core_sort_key(b.category))
            .then_with(|| b.rarity.cmp(&a.rarity))
            .then_with(|| a.name.cmp(&b.name))
    });
    cores
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum GroupKey {
    ByGroup(i32, String),
    ByName(String),
}

fn make_group_key(s: &RawSpark) -> GroupKey {
    if s.factor_group_id > 0 {
        GroupKey::ByGroup(s.factor_group_id, String::new())
    } else {
        GroupKey::ByName(s.name.clone())
    }
}

fn group_category_across_gens(
    gens: [&[RawSpark]; 3],
    predicate: impl Fn(SparkCategory) -> bool,
) -> Vec<GroupedSpark> {
    let mut map: BTreeMap<(u8, GroupKey), GroupedSpark> = BTreeMap::new();
    for (gen_idx, list) in gens.iter().enumerate() {
        for spark in *list {
            if !predicate(spark.category) || spark.name.trim().is_empty() {
                continue;
            }
            let key = (spark.category.white_rank(), make_group_key(spark));
            let entry = map.entry(key).or_insert_with(|| GroupedSpark {
                factor_group_id: spark.factor_group_id,
                category: spark.category,
                name: spark.name.clone(),
                stars: [0, 0, 0],
            });
            entry.stars[gen_idx] += spark.rarity.max(0);
        }
    }
    let mut out: Vec<GroupedSpark> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.total_stars()
            .cmp(&a.total_stars())
            .then_with(|| b.gen_count().cmp(&a.gen_count()))
            .then_with(|| a.category.white_rank().cmp(&b.category.white_rank()))
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

pub fn summarize_parent(raw: &ParentRawSparks) -> ParentSummary {
    let p_cores = collect_core_sparks(&raw.self_sparks);
    let g1_cores = collect_core_sparks(&raw.gp1_sparks);
    let g2_cores = collect_core_sparks(&raw.gp2_sparks);

    let all_gens: [&[RawSpark]; 3] = [&raw.self_sparks, &raw.gp1_sparks, &raw.gp2_sparks];
    let blue_totals = group_category_across_gens(all_gens, |c| c == SparkCategory::Blue);
    let pink_totals = group_category_across_gens(all_gens, |c| c == SparkCategory::Pink);
    let whites = group_category_across_gens(all_gens, SparkCategory::is_white);

    ParentSummary {
        name: if raw.name.trim().is_empty() {
            "Parent".to_string()
        } else {
            raw.name.clone()
        },
        gens: [
            GenCoreSparks {
                tag: "P",
                owner_name: raw.name.clone(),
                sparks: p_cores,
            },
            GenCoreSparks {
                tag: "G1",
                owner_name: raw.gp1_name.clone(),
                sparks: g1_cores,
            },
            GenCoreSparks {
                tag: "G2",
                owner_name: raw.gp2_name.clone(),
                sparks: g2_cores,
            },
        ],
        blue_totals,
        pink_totals,
        whites,
    }
}

fn aggregate_totals<'a>(groups: impl Iterator<Item = &'a GroupedSpark>) -> Vec<(String, i32)> {
    let mut totals: BTreeMap<(i32, String), (String, i32)> = BTreeMap::new();
    for g in groups {
        let key = if g.factor_group_id > 0 {
            (g.factor_group_id, String::new())
        } else {
            (0, g.name.clone())
        };
        let entry = totals.entry(key).or_insert_with(|| (g.name.clone(), 0));
        entry.1 += g.total_stars();
    }
    let mut sorted: Vec<(String, i32)> = totals.into_values().collect();
    sorted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    sorted
}

pub fn build_combined_summary_line(parents: &[&ParentSummary]) -> String {
    let blues = aggregate_totals(parents.iter().flat_map(|p| p.blue_totals.iter()));
    let pinks = aggregate_totals(parents.iter().flat_map(|p| p.pink_totals.iter()));

    let fmt_list = |items: &[(String, i32)]| -> String {
        items
            .iter()
            .map(|(name, stars)| format!("{name} ★{stars}"))
            .collect::<Vec<_>>()
            .join("  ")
    };

    let mut sections = Vec::new();
    if !blues.is_empty() {
        sections.push(format!("Blue: {}", fmt_list(&blues)));
    }
    if !pinks.is_empty() {
        sections.push(format!("Pink: {}", fmt_list(&pinks)));
    }
    if sections.is_empty() {
        "No Blue / Pink sparks".to_string()
    } else {
        sections.join("   |   ")
    }
}

#[derive(Debug, Clone)]
pub struct LayoutBox {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [f32; 4],
    pub visual_kind: BoxVisualKind,
    pub raycast_target: bool,
    pub click_target: ClickTarget,
}

#[derive(Debug, Clone)]
pub struct LayoutText {
    pub name: String,
    pub text: String,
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

#[derive(Debug, Clone)]
pub enum LayoutElement {
    Box(LayoutBox),
    Text(LayoutText),
}

#[derive(Debug, Clone)]
pub struct LayoutPlan {
    pub width: f32,
    pub height: f32,
    pub tier: usize,
    pub fits_viewport: bool,
    pub elements: Vec<LayoutElement>,
}

#[derive(Debug, Clone, Copy)]
struct TierMetrics {
    header_font: i32,
    core_font: i32,
    white_font: i32,
    pad: f32,
    gap: f32,
    summary_h: f32,
    header_h: f32,
    core_row_h: f32,
    white_row_h: f32,
    max_white_cols: usize,
}

const TIERS: [TierMetrics; 5] = [
    TierMetrics {
        header_font: 25,
        core_font: 20,
        white_font: 20,
        pad: 12.0,
        gap: 6.0,
        summary_h: 40.0,
        header_h: 40.0,
        core_row_h: 36.0,
        white_row_h: 36.0,
        max_white_cols: 2,
    },
    TierMetrics {
        header_font: 23,
        core_font: 19,
        white_font: 18,
        pad: 10.0,
        gap: 5.0,
        summary_h: 36.0,
        header_h: 36.0,
        core_row_h: 33.0,
        white_row_h: 31.0,
        max_white_cols: 2,
    },
    TierMetrics {
        header_font: 21,
        core_font: 17,
        white_font: 16,
        pad: 10.0,
        gap: 5.0,
        summary_h: 34.0,
        header_h: 34.0,
        core_row_h: 30.0,
        white_row_h: 28.0,
        max_white_cols: 3,
    },
    TierMetrics {
        header_font: 18,
        core_font: 15,
        white_font: 14,
        pad: 8.0,
        gap: 4.0,
        summary_h: 28.0,
        header_h: 28.0,
        core_row_h: 25.0,
        white_row_h: 24.0,
        max_white_cols: 3,
    },
    TierMetrics {
        header_font: 16,
        core_font: 14,
        white_font: 13,
        pad: 6.0,
        gap: 3.0,
        summary_h: 24.0,
        header_h: 24.0,
        core_row_h: 22.0,
        white_row_h: 20.0,
        max_white_cols: 4,
    },
];

fn scaled_font(base: i32, scale: f32) -> i32 {
    ((base as f32) * scale).round().clamp(10.0, 34.0) as i32
}

fn white_columns(card_w: f32, max_cols: usize, gap: f32) -> usize {
    let by_width = ((card_w + gap) / (MIN_WHITE_CELL_W + gap)).floor().max(1.0) as usize;
    by_width.min(max_cols).max(1)
}

fn core_pill_width(total_w: f32, count: usize, gap: f32) -> f32 {
    let cols = count.max(3) as f32;
    (total_w - gap * (cols - 1.0)) / cols
}

fn measure_parent_block_height(
    summary: &ParentSummary,
    card_w: f32,
    t: &TierMetrics,
    scale: f32,
) -> f32 {
    let header_font = scaled_font(t.header_font, scale);
    let core_font = scaled_font(t.core_font, scale);
    let white_font = scaled_font(t.white_font, scale);

    let header_h = t.header_h.max(header_font as f32 + 8.0);
    let core_row_h = t.core_row_h.max(core_font as f32 + 8.0);
    let white_row_h = t.white_row_h.max(white_font as f32 + 6.0);

    let inner_w = (card_w - t.pad * 2.0).max(80.0);
    let cols = white_columns(inner_w, t.max_white_cols, t.gap);
    let white_rows = if summary.whites.is_empty() {
        1
    } else {
        summary.whites.len().div_ceil(cols)
    };

    let gen_rows_h = 3.0 * core_row_h + 2.0 * t.gap;
    let whites_h =
        (white_rows as f32) * white_row_h + ((white_rows.saturating_sub(1)) as f32) * t.gap;
    t.pad + header_h + t.gap + gen_rows_h + t.gap * 1.5 + whites_h + t.pad
}

#[allow(clippy::too_many_arguments)]
fn emit_parent_block(
    elems: &mut Vec<LayoutElement>,
    prefix: &str,
    parent_idx: usize,
    is_single_view: bool,
    summary: &ParentSummary,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    t: &TierMetrics,
    scale: f32,
) {
    let header_font = scaled_font(t.header_font, scale);
    let core_font = scaled_font(t.core_font, scale);
    let white_font = scaled_font(t.white_font, scale);

    let header_h = t.header_h.max(header_font as f32 + 8.0);
    let core_row_h = t.core_row_h.max(core_font as f32 + 8.0);
    let white_row_h = t.white_row_h.max(white_font as f32 + 6.0);

    elems.push(LayoutElement::Box(LayoutBox {
        name: format!("{prefix}_Card"),
        x,
        y,
        w,
        h,
        color: PARENT_CARD_BG,
        visual_kind: BoxVisualKind::WhitePill,
        raycast_target: false,
        click_target: ClickTarget::None,
    }));

    let mut cur_y = y + t.pad;
    let inner_x = x + t.pad;
    let inner_w = (w - t.pad * 2.0).max(80.0);

    let header_color = if is_single_view {
        HEADER_DETAIL
    } else if parent_idx == 0 {
        HEADER_LEGACY_1
    } else {
        HEADER_LEGACY_2
    };
    elems.push(LayoutElement::Box(LayoutBox {
        name: format!("{prefix}_HeaderBg"),
        x: inner_x,
        y: cur_y,
        w: inner_w,
        h: header_h,
        color: header_color,
        visual_kind: BoxVisualKind::WhitePill,
        raycast_target: !is_single_view,
        click_target: if is_single_view {
            ClickTarget::None
        } else {
            ClickTarget::ParentHeader(parent_idx)
        },
    }));

    let total_whites = summary.whites.len();
    let total_white_stars: i32 = summary.whites.iter().map(GroupedSpark::total_stars).sum();
    let cue = if is_single_view { "" } else { "  ›" };
    let header_text = if total_whites > 0 {
        format!(
            "{}  ({total_whites} white · {total_white_stars}★){cue}",
            summary.name
        )
    } else {
        format!("{}{cue}", summary.name)
    };
    elems.push(LayoutElement::Text(LayoutText {
        name: format!("{prefix}_HeaderTxt"),
        text: header_text,
        x: inner_x + 10.0,
        y: cur_y,
        w: (inner_w - 20.0).max(40.0),
        h: header_h,
        font_size: header_font,
        min_font_size: (header_font - 4).max(10),
        best_fit: true,
        alignment: TEXT_ANCHOR_MIDDLE_LEFT,
        bold: true,
        color: TEXT_ON_COLOR,
        outline_color: TEXT_OUTLINE_ON_COLOR,
        wrap_horizontal: true,
    }));
    cur_y += header_h + t.gap;

    // 3 generation core rows: P, G1, G2
    let tag_w = 40.0;
    let pills_x = inner_x + tag_w + t.gap;
    let pills_w = (inner_w - tag_w - t.gap).max(60.0);

    for (gi, gen) in summary.gens.iter().enumerate() {
        elems.push(LayoutElement::Box(LayoutBox {
            name: format!("{prefix}_Gen{gi}_Bg"),
            x: inner_x,
            y: cur_y,
            w: inner_w,
            h: core_row_h,
            color: GEN_ROW_BG,
            visual_kind: BoxVisualKind::Plain,
            raycast_target: false,
            click_target: ClickTarget::None,
        }));
        elems.push(LayoutElement::Box(LayoutBox {
            name: format!("{prefix}_Gen{gi}_TagBg"),
            x: inner_x + 2.0,
            y: cur_y + 2.0,
            w: tag_w - 4.0,
            h: (core_row_h - 4.0).max(12.0),
            color: GEN_TAG_BG,
            visual_kind: BoxVisualKind::WhitePill,
            raycast_target: false,
            click_target: ClickTarget::None,
        }));
        elems.push(LayoutElement::Text(LayoutText {
            name: format!("{prefix}_Gen{gi}_Tag"),
            text: gen.tag.to_string(),
            x: inner_x + 2.0,
            y: cur_y,
            w: tag_w - 4.0,
            h: core_row_h,
            font_size: (core_font - 1).max(10),
            min_font_size: 9,
            best_fit: true,
            alignment: TEXT_ANCHOR_MIDDLE_CENTER,
            bold: true,
            color: TEXT_GEN_TAG,
            outline_color: None,
            wrap_horizontal: true,
        }));

        if gen.sparks.is_empty() {
            let empty_label = if gen.owner_name.is_empty() {
                "-".to_string()
            } else {
                format!("{} (no core sparks)", gen.owner_name)
            };
            elems.push(LayoutElement::Text(LayoutText {
                name: format!("{prefix}_Gen{gi}_Empty"),
                text: empty_label,
                x: pills_x + 4.0,
                y: cur_y,
                w: (pills_w - 8.0).max(30.0),
                h: core_row_h,
                font_size: core_font,
                min_font_size: 9,
                best_fit: true,
                alignment: TEXT_ANCHOR_MIDDLE_LEFT,
                bold: false,
                color: TEXT_BADGE_SINGLE,
                outline_color: None,
                wrap_horizontal: true,
            }));
        } else {
            let pill_w = core_pill_width(pills_w, gen.sparks.len(), t.gap);
            for (si, spark) in gen.sparks.iter().enumerate() {
                let px = pills_x + (si as f32) * (pill_w + t.gap);
                elems.push(LayoutElement::Box(LayoutBox {
                    name: format!("{prefix}_Gen{gi}_CoreBg{si}"),
                    x: px,
                    y: cur_y + 1.0,
                    w: pill_w,
                    h: (core_row_h - 2.0).max(12.0),
                    color: spark.category.box_color(false),
                    visual_kind: spark.category.visual_kind(),
                    raycast_target: true,
                    click_target: ClickTarget::Spark {
                        parent_idx,
                        factor_group_id: spark.factor_group_id,
                        category: spark.category,
                        name: spark.name.clone(),
                    },
                }));
                elems.push(LayoutElement::Text(LayoutText {
                    name: format!("{prefix}_Gen{gi}_CoreTxt{si}"),
                    text: format!("{} ★{}", spark.name, spark.rarity),
                    x: px + 8.0,
                    y: cur_y,
                    w: (pill_w - 16.0).max(20.0),
                    h: core_row_h,
                    font_size: core_font,
                    min_font_size: 9,
                    best_fit: true,
                    alignment: TEXT_ANCHOR_MIDDLE_LEFT,
                    bold: true,
                    color: TEXT_ON_COLOR,
                    outline_color: TEXT_OUTLINE_ON_COLOR,
                    wrap_horizontal: true,
                }));
            }
        }
        cur_y += core_row_h + t.gap;
    }

    cur_y += t.gap * 0.5;

    // White sparks deduplicated grid
    if summary.whites.is_empty() {
        elems.push(LayoutElement::Box(LayoutBox {
            name: format!("{prefix}_WhiteEmptyBg"),
            x: inner_x,
            y: cur_y,
            w: inner_w,
            h: white_row_h,
            color: WHITE_SKILL_BG,
            visual_kind: BoxVisualKind::WhitePill,
            raycast_target: false,
            click_target: ClickTarget::None,
        }));
        elems.push(LayoutElement::Text(LayoutText {
            name: format!("{prefix}_WhiteEmptyTxt"),
            text: "No white sparks".to_string(),
            x: inner_x + 10.0,
            y: cur_y,
            w: (inner_w - 20.0).max(40.0),
            h: white_row_h,
            font_size: white_font,
            min_font_size: 9,
            best_fit: true,
            alignment: TEXT_ANCHOR_MIDDLE_LEFT,
            bold: false,
            color: TEXT_BADGE_SINGLE,
            outline_color: None,
            wrap_horizontal: true,
        }));
        return;
    }

    let cols = white_columns(inner_w, t.max_white_cols, t.gap);
    let cell_w = (inner_w - t.gap * ((cols - 1) as f32)) / (cols as f32);

    for (idx, w_spark) in summary.whites.iter().enumerate() {
        let row = idx / cols;
        let col = idx % cols;
        let cx = inner_x + (col as f32) * (cell_w + t.gap);
        let cy = cur_y + (row as f32) * (white_row_h + t.gap);
        let is_multi = w_spark.gen_count() >= 2;

        let badge_w = if is_multi {
            104.0f32.min(cell_w * 0.36).max(56.0)
        } else {
            68.0f32.min(cell_w * 0.30).max(42.0)
        };

        elems.push(LayoutElement::Box(LayoutBox {
            name: format!("{prefix}_WBg{idx}"),
            x: cx,
            y: cy,
            w: cell_w,
            h: white_row_h,
            color: w_spark.category.box_color(is_multi),
            visual_kind: w_spark.category.visual_kind(),
            raycast_target: true,
            click_target: ClickTarget::Spark {
                parent_idx,
                factor_group_id: w_spark.factor_group_id,
                category: w_spark.category,
                name: w_spark.name.clone(),
            },
        }));

        let name_w = (cell_w - badge_w - 16.0).max(28.0);
        elems.push(LayoutElement::Text(LayoutText {
            name: format!("{prefix}_WName{idx}"),
            text: w_spark.name.clone(),
            x: cx + 8.0,
            y: cy,
            w: name_w,
            h: white_row_h,
            font_size: white_font,
            min_font_size: 9,
            best_fit: true,
            alignment: TEXT_ANCHOR_MIDDLE_LEFT,
            bold: is_multi,
            color: if is_multi {
                TEXT_DARK_MULTI
            } else {
                TEXT_DARK_BROWN
            },
            outline_color: None,
            wrap_horizontal: true,
        }));

        elems.push(LayoutElement::Text(LayoutText {
            name: format!("{prefix}_WBadge{idx}"),
            text: w_spark.badge_text(),
            x: cx + cell_w - badge_w - 8.0,
            y: cy,
            w: badge_w,
            h: white_row_h,
            font_size: (white_font - 1).max(10),
            min_font_size: 9,
            best_fit: true,
            alignment: TEXT_ANCHOR_MIDDLE_RIGHT,
            bold: true,
            color: if is_multi {
                TEXT_BADGE_MULTI
            } else {
                TEXT_BADGE_SINGLE
            },
            outline_color: None,
            wrap_horizontal: true,
        }));
    }
}

fn emit_summary_bar(
    elems: &mut Vec<LayoutElement>,
    parents: &[&ParentSummary],
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    font_size: i32,
) {
    elems.push(LayoutElement::Box(LayoutBox {
        name: "SummaryBarBg".to_string(),
        x,
        y,
        w,
        h,
        color: SUMMARY_BG,
        visual_kind: BoxVisualKind::WhitePill,
        raycast_target: false,
        click_target: ClickTarget::None,
    }));
    elems.push(LayoutElement::Box(LayoutBox {
        name: "SummaryBarAccent".to_string(),
        x,
        y: y + 3.0,
        w: 5.0,
        h: (h - 6.0).max(8.0),
        color: SUMMARY_ACCENT,
        visual_kind: BoxVisualKind::Plain,
        raycast_target: false,
        click_target: ClickTarget::None,
    }));
    let legend_w = 88.0f32.min((w * 0.22).max(60.0));
    let text_w = (w - legend_w - 22.0).max(40.0);
    elems.push(LayoutElement::Text(LayoutText {
        name: "SummaryBarTxt".to_string(),
        text: build_combined_summary_line(parents),
        x: x + 12.0,
        y,
        w: text_w,
        h,
        font_size,
        min_font_size: 10,
        best_fit: true,
        alignment: TEXT_ANCHOR_MIDDLE_LEFT,
        bold: true,
        color: TEXT_DARK_BROWN,
        outline_color: None,
        wrap_horizontal: true,
    }));
    elems.push(LayoutElement::Text(LayoutText {
        name: "SummaryLegendTxt".to_string(),
        text: "P / G1 / G2".to_string(),
        x: x + w - legend_w - 8.0,
        y,
        w: legend_w,
        h,
        font_size: (font_size - 1).max(10),
        min_font_size: 9,
        best_fit: true,
        alignment: TEXT_ANCHOR_MIDDLE_RIGHT,
        bold: true,
        color: SUMMARY_ACCENT,
        outline_color: None,
        wrap_horizontal: true,
    }));
}

fn build_two_parents_at_tier(
    p1: &ParentSummary,
    p2: &ParentSummary,
    viewport_w: f32,
    viewport_h: f32,
    scale: f32,
    tier_idx: usize,
) -> LayoutPlan {
    let t = &TIERS[tier_idx];
    let w = viewport_w.max(300.0);
    let inner_w = (w - t.pad * 2.0).max(200.0);
    let summary_font = scaled_font(t.core_font, scale);
    let summary_h = t.summary_h.max(summary_font as f32 + 8.0);
    let side_by_side = w >= SIDE_BY_SIDE_MIN_W;

    let (p1_h, p2_h, body_h) = if side_by_side {
        let col_w = (inner_w - t.gap) * 0.5;
        let h1 = measure_parent_block_height(p1, col_w, t, scale);
        let h2 = measure_parent_block_height(p2, col_w, t, scale);
        let shared = h1.max(h2);
        (shared, shared, shared)
    } else {
        let h1 = measure_parent_block_height(p1, inner_w, t, scale);
        let h2 = measure_parent_block_height(p2, inner_w, t, scale);
        (h1, h2, h1 + t.gap + h2)
    };

    let total_h = t.pad + summary_h + t.gap + body_h + t.pad;
    let mut elems = Vec::new();
    elems.push(LayoutElement::Box(LayoutBox {
        name: "PanelBg".to_string(),
        x: 0.0,
        y: 0.0,
        w,
        h: total_h,
        color: OUTER_BG,
        visual_kind: BoxVisualKind::Plain,
        raycast_target: true,
        click_target: ClickTarget::None,
    }));
    emit_summary_bar(
        &mut elems,
        &[p1, p2],
        t.pad,
        t.pad,
        inner_w,
        summary_h,
        summary_font,
    );

    let body_y = t.pad + summary_h + t.gap;
    if side_by_side {
        let col_w = (inner_w - t.gap) * 0.5;
        emit_parent_block(
            &mut elems, "P1", 0, false, p1, t.pad, body_y, col_w, p1_h, t, scale,
        );
        emit_parent_block(
            &mut elems,
            "P2",
            1,
            false,
            p2,
            t.pad + col_w + t.gap,
            body_y,
            col_w,
            p2_h,
            t,
            scale,
        );
    } else {
        emit_parent_block(
            &mut elems, "P1", 0, false, p1, t.pad, body_y, inner_w, p1_h, t, scale,
        );
        emit_parent_block(
            &mut elems,
            "P2",
            1,
            false,
            p2,
            t.pad,
            body_y + p1_h + t.gap,
            inner_w,
            p2_h,
            t,
            scale,
        );
    }

    LayoutPlan {
        width: w,
        height: total_h,
        tier: tier_idx,
        fits_viewport: total_h <= viewport_h,
        elements: elems,
    }
}

fn build_single_parent_at_tier(
    p: &ParentSummary,
    viewport_w: f32,
    viewport_h: f32,
    scale: f32,
    tier_idx: usize,
) -> LayoutPlan {
    let t = TIERS[tier_idx];

    let w = viewport_w.max(280.0);
    let inner_w = (w - t.pad * 2.0).max(200.0);
    let summary_font = scaled_font(t.core_font, scale);
    let summary_h = t.summary_h.max(summary_font as f32 + 8.0);
    let block_h = measure_parent_block_height(p, inner_w, &t, scale);
    let total_h = t.pad + summary_h + t.gap + block_h + t.pad;

    let mut elems = Vec::new();
    elems.push(LayoutElement::Box(LayoutBox {
        name: "PanelBg".to_string(),
        x: 0.0,
        y: 0.0,
        w,
        h: total_h,
        color: OUTER_BG,
        visual_kind: BoxVisualKind::Plain,
        raycast_target: true,
        click_target: ClickTarget::None,
    }));
    emit_summary_bar(
        &mut elems,
        &[p],
        t.pad,
        t.pad,
        inner_w,
        summary_h,
        summary_font,
    );
    emit_parent_block(
        &mut elems,
        "P1",
        0,
        true,
        p,
        t.pad,
        t.pad + summary_h + t.gap,
        inner_w,
        block_h,
        &t,
        scale,
    );

    LayoutPlan {
        width: w,
        height: total_h,
        tier: tier_idx,
        fits_viewport: total_h <= viewport_h,
        elements: elems,
    }
}

pub fn layout_two_parents(
    p1: &ParentSummary,
    p2: &ParentSummary,
    viewport_w: f32,
    viewport_h: f32,
    font_scale: f32,
) -> LayoutPlan {
    let scale = if font_scale.is_finite() {
        font_scale.clamp(0.7, 1.5)
    } else {
        1.0
    };
    let vh = viewport_h.max(120.0);
    for tier_idx in 0..TIERS.len() {
        let plan = build_two_parents_at_tier(p1, p2, viewport_w, vh, scale, tier_idx);
        if plan.fits_viewport || tier_idx + 1 == TIERS.len() {
            return plan;
        }
    }
    unreachable!()
}

pub fn layout_single_parent(
    p: &ParentSummary,
    viewport_w: f32,
    viewport_h: f32,
    font_scale: f32,
) -> LayoutPlan {
    let scale = if font_scale.is_finite() {
        font_scale.clamp(0.7, 1.5)
    } else {
        1.0
    };
    let vh = viewport_h.max(120.0);
    for tier_idx in 0..TIERS.len() {
        let plan = build_single_parent_at_tier(p, viewport_w, vh, scale, tier_idx);
        if plan.fits_viewport || tier_idx + 1 == TIERS.len() {
            return plan;
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(group_id: i32, cat: SparkCategory, name: &str, rarity: i32) -> RawSpark {
        RawSpark {
            factor_group_id: group_id,
            category: cat,
            name: name.to_string(),
            rarity,
        }
    }

    #[test]
    fn groups_duplicate_whites_and_formats_generation_badges() {
        let input = ParentRawSparks {
            name: "Oguri Cap".to_string(),
            self_sparks: vec![
                raw(101, SparkCategory::Blue, "Power", 3),
                raw(201, SparkCategory::Pink, "Mile", 2),
                raw(301, SparkCategory::Green, "Triumphant Pulse", 2),
                raw(401, SparkCategory::WhiteSkill, "Corner Recovery", 3),
                raw(402, SparkCategory::WhiteSkill, "URA Finale", 3),
            ],
            gp1_name: "Maruzensky".to_string(),
            gp1_sparks: vec![
                raw(102, SparkCategory::Blue, "Speed", 3),
                raw(401, SparkCategory::WhiteSkill, "Corner Recovery", 2),
                raw(403, SparkCategory::WhiteRace, "Tokyo Racecourse", 2),
            ],
            gp2_name: "Symboli Rudolf".to_string(),
            gp2_sparks: vec![
                raw(102, SparkCategory::Blue, "Speed", 3),
                raw(401, SparkCategory::WhiteSkill, "Corner Recovery", 1),
                raw(402, SparkCategory::WhiteSkill, "URA Finale", 2),
                raw(404, SparkCategory::WhiteScenario, "Trackblazer", 1),
            ],
        };

        let summary = summarize_parent(&input);
        assert_eq!(summary.whites.len(), 4);

        assert_eq!(summary.whites[0].name, "Corner Recovery");
        assert_eq!(summary.whites[0].stars, [3, 2, 1]);
        assert_eq!(summary.whites[0].badge_text(), "6★ 3/2/1");

        assert_eq!(summary.whites[1].name, "URA Finale");
        assert_eq!(summary.whites[1].stars, [3, 0, 2]);
        assert_eq!(summary.whites[1].badge_text(), "5★ 3/-/2");

        let tokyo = summary
            .whites
            .iter()
            .find(|w| w.name == "Tokyo Racecourse")
            .unwrap();
        assert_eq!(tokyo.badge_text(), "-/2/-");
        let trackblazer = summary
            .whites
            .iter()
            .find(|w| w.name == "Trackblazer")
            .unwrap();
        assert_eq!(trackblazer.badge_text(), "-/-/1");
    }

    #[test]
    fn combined_summary_sums_blue_and_pink_across_both_parents() {
        let p1 = summarize_parent(&ParentRawSparks {
            name: "Parent A".into(),
            self_sparks: vec![
                raw(1, SparkCategory::Blue, "Speed", 3),
                raw(10, SparkCategory::Pink, "Mile", 3),
            ],
            gp1_sparks: vec![raw(1, SparkCategory::Blue, "Speed", 3)],
            gp2_sparks: vec![raw(2, SparkCategory::Blue, "Stamina", 2)],
            ..Default::default()
        });
        let p2 = summarize_parent(&ParentRawSparks {
            name: "Parent B".into(),
            self_sparks: vec![
                raw(1, SparkCategory::Blue, "Speed", 3),
                raw(10, SparkCategory::Pink, "Mile", 2),
            ],
            gp1_sparks: vec![raw(11, SparkCategory::Pink, "Turf", 3)],
            ..Default::default()
        });

        let line = build_combined_summary_line(&[&p1, &p2]);
        assert_eq!(
            line,
            "Blue: Speed ★9  Stamina ★2   |   Pink: Mile ★5  Turf ★3"
        );
    }

    #[test]
    fn auto_fit_selects_higher_density_tier_for_many_whites_without_scroll() {
        let mut self_sparks = vec![
            raw(1, SparkCategory::Blue, "Speed", 3),
            raw(10, SparkCategory::Pink, "Turf", 3),
        ];
        let mut gp1_sparks = vec![raw(2, SparkCategory::Blue, "Power", 3)];
        let mut gp2_sparks = vec![raw(11, SparkCategory::Pink, "Mile", 3)];

        for i in 0..12 {
            self_sparks.push(raw(
                100 + i,
                SparkCategory::WhiteSkill,
                &format!("Skill {i}"),
                2,
            ));
        }
        for i in 12..22 {
            gp1_sparks.push(raw(
                100 + i,
                SparkCategory::WhiteRace,
                &format!("Race {i}"),
                2,
            ));
        }
        for i in 22..32 {
            gp2_sparks.push(raw(
                100 + i,
                SparkCategory::WhiteScenario,
                &format!("Scenario {i}"),
                1,
            ));
        }

        let p1 = summarize_parent(&ParentRawSparks {
            name: "Heavy Parent 1".into(),
            self_sparks,
            gp1_sparks,
            gp2_sparks,
            ..Default::default()
        });
        let p2 = p1.clone();

        // Steam right-band viewport (~968x1680) fits 32+32 whites cleanly, stepping past Tier 0 into Tier >= 1.
        let plan = layout_two_parents(&p1, &p2, 968.0, 1680.0, 1.0);
        assert!(
            plan.fits_viewport,
            "expected height {} <= 1680",
            plan.height
        );
        assert!(
            plan.tier > 0,
            "expected compaction tier > 0, got {}",
            plan.tier
        );
    }

    #[test]
    fn two_parent_layout_switches_to_stacked_below_1350px_and_stays_in_bounds() {
        let p1 = summarize_parent(&ParentRawSparks {
            name: "P1".into(),
            self_sparks: vec![
                raw(1, SparkCategory::Blue, "Speed", 3),
                raw(100, SparkCategory::WhiteSkill, "Focus", 2),
            ],
            ..Default::default()
        });
        let p2 = summarize_parent(&ParentRawSparks {
            name: "P2".into(),
            self_sparks: vec![
                raw(2, SparkCategory::Blue, "Stamina", 3),
                raw(101, SparkCategory::WhiteSkill, "Swinging Maestro", 3),
            ],
            ..Default::default()
        });

        let wide = layout_two_parents(&p1, &p2, 1400.0, 960.0, 1.0);
        let stacked = layout_two_parents(&p1, &p2, 968.0, 1680.0, 1.0);
        assert!(
            stacked.height > wide.height,
            "stacked mode should be taller than side-by-side"
        );

        let has_p1_header_click = stacked.elements.iter().any(|e| {
            matches!(
                e,
                LayoutElement::Box(b) if b.click_target == ClickTarget::ParentHeader(0)
            )
        });
        let has_spark_click = stacked.elements.iter().any(|e| {
            matches!(
                e,
                LayoutElement::Box(b)
                    if matches!(
                        &b.click_target,
                        ClickTarget::Spark {
                            parent_idx: 1,
                            factor_group_id: 101,
                            category: SparkCategory::WhiteSkill,
                            name,
                        } if name == "Swinging Maestro"
                    )
            )
        });
        assert!(has_p1_header_click);
        assert!(has_spark_click);

        for elem in &stacked.elements {
            let (x, y, w, h) = match elem {
                LayoutElement::Box(b) => (b.x, b.y, b.w, b.h),
                LayoutElement::Text(t) => (t.x, t.y, t.w, t.h),
            };
            assert!(x >= 0.0 && y >= 0.0, "negative pos ({x}, {y})");
            assert!(
                x + w <= stacked.width + 0.5,
                "x overflow: {} > {}",
                x + w,
                stacked.width
            );
            assert!(
                y + h <= stacked.height + 0.5,
                "y overflow: {} > {}",
                y + h,
                stacked.height
            );
        }
    }

    #[test]
    fn single_parent_layout_fits_detail_viewport() {
        let mut self_sparks = vec![
            raw(1, SparkCategory::Blue, "Speed", 3),
            raw(10, SparkCategory::Pink, "Mile", 3),
            raw(20, SparkCategory::Green, "Unique", 2),
        ];
        for i in 0..22 {
            self_sparks.push(raw(
                100 + i,
                SparkCategory::WhiteSkill,
                &format!("White {i}"),
                2,
            ));
        }
        let p = summarize_parent(&ParentRawSparks {
            name: "Solo Parent".into(),
            self_sparks,
            ..Default::default()
        });

        let plan = layout_single_parent(&p, 1024.0, 568.0, 1.0);
        assert!(
            plan.fits_viewport,
            "expected single-parent plan {} <= 568",
            plan.height
        );
    }
}
