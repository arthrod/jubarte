// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
// SPDX-FileCopyrightText: 2023 Ismael Shakverdiev
//
// SPDX-License-Identifier: Apache-2.0 AND MIT

//! OMML bar fractions, radicals, and stretchy delimiters as a box.
//!
//! The fraction, radical, and delimiter arithmetic follows markdown2pdf
//! (MIT, Ismael Shakverdiev, 2023). Constants come from the font's MATH
//! table. Two numbers do not: a delimiter is at least 0.9 em tall (MATH
//! has no minimum), and a superscript inside one of these boxes keeps
//! today's 0.65 size and +0.35 em shift.

use super::math_font::{MathFont, Stretch};
use crate::namespaces::{M, W};
use crate::xmllinq::{Dom, NodeId};

/// One positioned glyph. `y` grows up from the box baseline.
/// `text` is the searchable character; empty on an assembly extender.
#[derive(Debug, Clone)]
pub(crate) struct MathGlyph {
    pub text: String,
    pub gid: u16,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

/// A horizontal rule. `y_top` is its top edge, up from the baseline.
#[derive(Debug, Clone)]
pub(crate) struct MathRule {
    pub x: f32,
    pub y_top: f32,
    pub w: f32,
    pub thickness: f32,
}

/// The space a hidden phantom keeps: [`fit`] measures it as it measures
/// ink, and nothing paints it. `top` and `bottom` are up from the
/// baseline.
#[derive(Debug, Clone)]
pub(crate) struct MathStrut {
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
    pub w: f32,
}

/// A laid-out equation: width, ascent, descent, glyphs, and rules.
#[derive(Debug, Clone, Default)]
pub(crate) struct MathBox {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
    pub glyphs: Vec<MathGlyph>,
    pub rules: Vec<MathRule>,
    /// Hidden phantoms' extents, carried up so a box around one stands
    /// as tall as with its content shown.
    pub struts: Vec<MathStrut>,
}

/// Lay out `node` (`m:oMath`, or one `m:f` / `m:rad` / `m:d`).
/// `display` is true when an `m:oMathPara` ancestor selects display style.
pub(crate) fn layout_node(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
) -> MathBox {
    layout(dom, node, font, size, display, 0)
}

/// Lay out the first `m:oMath` child of `omml`. `display` selects the
/// display MATH constants (an `m:oMathPara` ancestor in the document).
/// The collector calls [`layout_node`] on the element it already holds.
#[cfg(test)]
pub(crate) fn layout_omml(font: &MathFont, size: f32, display: bool, omml: &str) -> MathBox {
    let xml = format!(
        r#"<?xml version="1.0"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math"><w:body><w:p><m:oMath>{omml}</m:oMath></w:p></w:body></w:document>"#
    );
    let mut dom = Dom::new();
    let doc = dom.parse_xdocument(&xml);
    let Some(root) = dom.root(doc) else {
        return MathBox::default();
    };
    let Some(math) = dom
        .descendants(root, Some(&M::name("oMath")))
        .into_iter()
        .next()
    else {
        return MathBox::default();
    };
    layout_node(&dom, math, font, size, display)
}

const MAX_DEPTH: u32 = 64;

fn layout(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    if depth > MAX_DEPTH {
        return MathBox::default();
    }
    let next = depth + 1;
    if is(dom, node, "f") {
        return fraction(dom, node, font, size, display, next);
    }
    if is(dom, node, "rad") {
        return radical(dom, node, font, size, display, next);
    }
    if is(dom, node, "d") {
        return delimiter(dom, node, font, size, display, next);
    }
    if is(dom, node, "sSup") || is(dom, node, "sSub") || is(dom, node, "sSubSup") {
        return scripts(dom, node, font, size, display, next, false);
    }
    if is(dom, node, "sPre") {
        return scripts(dom, node, font, size, display, next, true);
    }
    if is(dom, node, "nary") {
        return nary(dom, node, font, size, display, next);
    }
    if is(dom, node, "phant") {
        return phantom(dom, node, font, size, display, next);
    }
    if is_math_run(dom, node) {
        return math_run(dom, node, font, size);
    }
    row_children(dom, node, font, size, display, next)
}

/// Whether the node is a math run: an m:r, or a w:r inside a formula.
fn is_math_run(dom: &Dom, node: NodeId) -> bool {
    is(dom, node, "r") || dom.name_is(node, &W::r())
}

fn is(dom: &Dom, node: NodeId, local: &str) -> bool {
    dom.name_is(node, &M::name(local))
}

fn is_property(dom: &Dom, node: NodeId) -> bool {
    dom.name(node)
        .is_some_and(|n| n.local_name().ends_with("Pr"))
}

fn child(dom: &Dom, node: NodeId, local: &str) -> Option<NodeId> {
    dom.element(node, &M::name(local))
}

fn val_of(dom: &Dom, node: NodeId) -> Option<&str> {
    dom.attribute(node, &M::name("val"))
        .or_else(|| super::attr_any(dom, node, "val"))
}

/// A present on/off element is on unless its value is 0, off, or false.
fn flag_on(dom: &Dom, parent: NodeId, local: &str) -> bool {
    let Some(el) = child(dom, parent, local) else {
        return false;
    };
    !matches!(val_of(dom, el), Some("0" | "off" | "false"))
}

fn row_children(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let mut pieces: Vec<RowPiece> = Vec::new();
    for child in dom
        .elements(node, None)
        .into_iter()
        .filter(|&c| !is_property(dom, c))
    {
        if is_math_run(dom, child) {
            // A run is split at its operators, so an operator inside a
            // run of several characters spaces itself as well.
            let text = text_in(dom, child);
            let upright = super::math_run_upright(dom, child) != Some(false);
            let mapped: String = text.chars().map(super::math_italic).collect();
            let covered = !upright && super::math_alphanumerics_cover(&text, &mapped);
            for (class, part) in split_operators(&text) {
                let part_mapped: String = part.chars().map(super::math_italic).collect();
                pieces.push(RowPiece {
                    kind: match class {
                        Some(class) => PieceKind::Op(class),
                        None => PieceKind::Text(Brackets::of(&part)),
                    },
                    box_: text_run_mapped(font, &part, &part_mapped, covered, size),
                });
            }
            continue;
        }
        let box_ = layout(dom, child, font, size, display, depth);
        // A delimiter is a fence: an operand, so an operator after it is
        // binary ("(a)+b" spaces as "a+b", `prev_is_operand`).
        let kind = if is(dom, child, "d") {
            PieceKind::Fence
        } else {
            PieceKind::Text(Brackets::default())
        };
        pieces.push(RowPiece { kind, box_ });
    }
    stack_row(pieces, size)
}

/// The spacing class of an operator character. A binary operator sits
/// between two operands; a relation opens an equation.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OpClass {
    Bin,
    Rel,
}

/// The brackets typed as text at a run piece's edges: "(" at its end
/// opens a group, ")" at its start closes one.
#[derive(Clone, Copy, Default)]
struct Brackets {
    /// The text ends with an opening bracket: an operator after it is
    /// unary ("(-x)").
    opens: bool,
    /// The text starts with a closing bracket: an operator before it has
    /// no operand on its right ("(a+)").
    closes: bool,
}

impl Brackets {
    fn of(text: &str) -> Self {
        Self {
            opens: text.chars().next_back().is_some_and(|c| {
                matches!(c, '(' | '[' | '{' | '\u{27E8}' | '\u{2308}' | '\u{230A}')
            }),
            closes: text.chars().next().is_some_and(|c| {
                matches!(c, ')' | ']' | '}' | '\u{27E9}' | '\u{2309}' | '\u{230B}')
            }),
        }
    }
}

/// What a row holds, in order.
#[derive(Clone, Copy)]
enum PieceKind {
    /// An operand: a run's text, or a child that is not a fence.
    Text(Brackets),
    /// An operator character.
    Op(OpClass),
    /// A delimiter: a fence group.
    Fence,
}

/// One piece of a row, laid out.
struct RowPiece {
    kind: PieceKind,
    box_: MathBox,
}

/// A binary operator takes 4/18 em on each side; a relation 5/18 em.
/// Word's PDF of the math phantom panel puts the operator of
/// "a + xyz + b" 2.97pt (about 4/18 em) after its operand.
const BIN_SPACE_EM: f32 = 4.0 / 18.0;
const REL_SPACE_EM: f32 = 5.0 / 18.0;

/// The operator characters Word spaces around.
fn op_class(c: char) -> Option<OpClass> {
    match c {
        '+' | '\u{2212}' | '-' | '\u{00B1}' | '\u{2213}' | '\u{00D7}' | '\u{00B7}' | '\u{00F7}'
        | '\u{2217}' => Some(OpClass::Bin),
        '=' | '\u{2260}' | '<' | '>' | '\u{2264}' | '\u{2265}' | '\u{2248}' | '\u{2261}'
        | '\u{2192}' | '\u{2208}' | '\u{2209}' | '\u{2282}' | '\u{2286}' => Some(OpClass::Rel),
        _ => None,
    }
}

/// The space an operator takes on each side, in em.
fn space_em(class: OpClass) -> f32 {
    match class {
        OpClass::Bin => BIN_SPACE_EM,
        OpClass::Rel => REL_SPACE_EM,
    }
}

/// A run's text, split at its operator characters: the text before an
/// operator, and the operator itself.
fn split_operators(text: &str) -> Vec<(Option<OpClass>, String)> {
    let mut out = Vec::new();
    let mut buf = String::new();
    for c in text.chars() {
        match op_class(c) {
            Some(class) => {
                if !buf.is_empty() {
                    out.push((None, std::mem::take(&mut buf)));
                }
                out.push((Some(class), c.to_string()));
            }
            None => buf.push(c),
        }
    }
    if !buf.is_empty() {
        out.push((None, buf));
    }
    out
}

/// Whether the piece before an operator is an operand. An operand is
/// text or a delimited group: Word spaces "(a)+b" as it spaces "a+b". An
/// operator that opens a row, or follows another operator or an opening
/// bracket, is unary.
fn prev_is_operand(pieces: &[RowPiece], i: usize) -> bool {
    i > 0
        && match pieces[i - 1].kind {
            PieceKind::Text(brackets) => !brackets.opens,
            PieceKind::Fence => true,
            PieceKind::Op(_) => false,
        }
}

/// Whether the piece after an operator is an operand: not a closing
/// bracket.
fn next_is_operand(pieces: &[RowPiece], i: usize) -> bool {
    pieces.get(i + 1).is_some_and(|piece| match piece.kind {
        PieceKind::Text(brackets) => !brackets.closes,
        PieceKind::Fence => true,
        PieceKind::Op(_) => false,
    })
}

/// Lay a row out: its pieces side by side, with the space Word puts
/// around an operator that sits between two operands.
fn stack_row(pieces: Vec<RowPiece>, size: f32) -> MathBox {
    let n = pieces.len();
    let mut binary = vec![false; n];
    for (i, piece) in pieces.iter().enumerate() {
        binary[i] = matches!(piece.kind, PieceKind::Op(_))
            && prev_is_operand(&pieces, i)
            && next_is_operand(&pieces, i);
    }
    // The space before a piece: the operator's own space, and the space
    // of the operator before it.
    let mut gaps = vec![0.0_f32; n];
    for i in 0..n {
        if let PieceKind::Op(class) = pieces[i].kind
            && binary[i]
        {
            gaps[i] += size * space_em(class);
        }
        if i > 0
            && let PieceKind::Op(class) = pieces[i - 1].kind
            && binary[i - 1]
        {
            gaps[i] += size * space_em(class);
        }
    }
    let mut out = MathBox::default();
    let mut x = 0.0;
    for (i, piece) in pieces.into_iter().enumerate() {
        x += gaps[i];
        let w = piece.box_.width;
        out.ascent = out.ascent.max(piece.box_.ascent);
        out.descent = out.descent.max(piece.box_.descent);
        append(&mut out, piece.box_, x, 0.0);
        x += w;
    }
    out.width = x;
    out
}

fn hstack(parts: Vec<MathBox>) -> MathBox {
    let mut out = MathBox::default();
    let mut x = 0.0;
    for part in parts {
        let w = part.width;
        out.ascent = out.ascent.max(part.ascent);
        out.descent = out.descent.max(part.descent);
        append(&mut out, part, x, 0.0);
        x += w;
    }
    out.width = x;
    out
}

fn append(out: &mut MathBox, mut part: MathBox, x: f32, y: f32) {
    for g in &mut part.glyphs {
        g.x += x;
        g.y += y;
    }
    for r in &mut part.rules {
        r.x += x;
        r.y_top += y;
    }
    for s in &mut part.struts {
        s.x += x;
        s.top += y;
        s.bottom += y;
    }
    out.glyphs.append(&mut part.glyphs);
    out.rules.append(&mut part.rules);
    out.struts.append(&mut part.struts);
}

fn fraction(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let kind = child(dom, node, "fPr")
        .and_then(|pr| child(dom, pr, "type"))
        .and_then(|t| val_of(dom, t))
        .unwrap_or("bar");
    if kind.eq_ignore_ascii_case("noBar") {
        return stacked(dom, node, font, size, display, depth);
    }
    if kind.eq_ignore_ascii_case("lin") || kind.eq_ignore_ascii_case("skw") {
        return row_children(dom, node, font, size, display, depth);
    }
    let c = font.constants();
    let rule = font.scale(c.fraction_rule_thickness, size);
    let axis = font.scale(c.axis_height, size);
    let (shift_up, shift_down, gap_up, gap_down) = if display {
        (
            c.fraction_num_display_shift_up,
            c.fraction_denom_display_shift_down,
            c.fraction_num_display_gap_min,
            c.fraction_denom_display_gap_min,
        )
    } else {
        (
            c.fraction_num_shift_up,
            c.fraction_denom_shift_down,
            c.fraction_num_gap_min,
            c.fraction_denom_gap_min,
        )
    };
    let op = if display {
        size
    } else {
        size * c.script_percent
    };
    let num = child(dom, node, "num")
        .map(|n| layout(dom, n, font, op, display, depth))
        .unwrap_or_default();
    let den = child(dom, node, "den")
        .map(|n| layout(dom, n, font, op, display, depth))
        .unwrap_or_default();
    let mut nu = font.scale(shift_up, size);
    let mut de = font.scale(shift_down, size);
    let gn = font.scale(gap_up, size);
    let gd = font.scale(gap_down, size);
    let bar_top = axis + rule / 2.0;
    let bar_bot = axis - rule / 2.0;
    if nu - num.descent < bar_top + gn {
        nu = bar_top + gn + num.descent;
    }
    if den.ascent - de > bar_bot - gd {
        de = den.ascent - bar_bot + gd;
    }
    // One rule-thickness of side padding, from the font. Not TeX's 0.12 em.
    let pad = rule;
    let content = num.width.max(den.width);
    let num_w = num.width;
    let den_w = den.width;
    let mut out = MathBox::default();
    append(&mut out, num, pad + (content - num_w) / 2.0, nu);
    append(&mut out, den, pad + (content - den_w) / 2.0, -de);
    out.rules.push(MathRule {
        x: 0.0,
        y_top: bar_top,
        w: content + 2.0 * pad,
        thickness: rule,
    });
    out.width = content + 2.0 * pad;
    fit(&mut out, font);
    out
}

/// noBar, nested: today's stack. Numerator +0.45 em, denominator −0.40 em,
/// both at 0.65 of the enclosing size.
fn stacked(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let op = size * 0.65;
    let num = child(dom, node, "num")
        .map(|n| layout(dom, n, font, op, display, depth))
        .unwrap_or_default();
    let den = child(dom, node, "den")
        .map(|n| layout(dom, n, font, op, display, depth))
        .unwrap_or_default();
    let up = size * 0.45;
    let down = size * 0.40;
    let content = num.width.max(den.width);
    let num_w = num.width;
    let den_w = den.width;
    let mut out = MathBox::default();
    append(&mut out, num, (content - num_w) / 2.0, up);
    append(&mut out, den, (content - den_w) / 2.0, -down);
    out.width = content;
    fit(&mut out, font);
    out
}

fn radical(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let c = font.constants();
    let rule = font.scale(c.radical_rule_thickness, size);
    let gap = if display {
        font.scale(c.radical_display_vertical_gap, size)
    } else {
        font.scale(c.radical_vertical_gap, size)
    };
    let extra = font.scale(c.radical_extra_ascender, size);
    let hide = child(dom, node, "radPr").is_some_and(|pr| flag_on(dom, pr, "degHide"));
    let body = child(dom, node, "e")
        .map(|n| layout(dom, n, font, size, display, depth))
        .unwrap_or_default();
    let need = body.ascent + body.descent + gap + rule;
    let sign = stretch_glyph(font, '\u{221A}', need, size, -body.descent, true);
    // A stretched radical can be an assembly. Its first glyph is the
    // bottom piece; the rule must meet the top of the entire sign.
    let sign_top = sign.ascent;
    let vinculum = sign_top.max(body.ascent + gap);
    let deg = if hide {
        None
    } else {
        child(dom, node, "deg")
            .map(|n| layout(dom, n, font, size * c.script_script_percent, display, depth))
    };
    let (kb, ka, deg_w) = if let Some(d) = &deg {
        (
            font.scale(c.radical_kern_before_degree, size),
            font.scale(c.radical_kern_after_degree, size),
            d.width,
        )
    } else {
        (0.0, 0.0, 0.0)
    };
    let left = kb + deg_w + ka;
    let mut out = MathBox::default();
    if let Some(d) = deg {
        let raise = (c.radical_degree_bottom_raise_percent * (vinculum + rule)).max(0.0);
        append(&mut out, d, kb, raise);
    }
    let sign_w = sign.width;
    let body_w = body.width;
    append(&mut out, sign, left, 0.0);
    append(&mut out, body, left + sign_w, 0.0);
    out.rules.push(MathRule {
        x: left + sign_w,
        y_top: vinculum + rule,
        w: body_w + rule,
        thickness: rule,
    });
    out.width = left + sign_w + body_w + rule;
    fit(&mut out, font);
    // The extra ascender is clearance above the rule, not ink.
    out.ascent = out.ascent.max(vinculum + rule + extra);
    out
}

fn delimiter(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let pr = child(dom, node, "dPr");
    let beg = fence_char(dom, pr, "begChr", '(');
    let sep = fence_char(dom, pr, "sepChr", '|');
    let end = fence_char(dom, pr, "endChr", ')');
    let grow = pr.is_none_or(|p| child(dom, p, "grow").is_none_or(|_| flag_on(dom, p, "grow")));
    let items: Vec<MathBox> = dom
        .elements(node, Some(&M::name("e")))
        .into_iter()
        .map(|e| layout(dom, e, font, size, display, depth))
        .collect();
    let content = hstack(items.clone());
    let axis = font.scale(font.constants().axis_height, size);
    let delta = (content.ascent - axis).max(content.descent + axis);
    // MATH does not say how tall a delimiter must be. TeX's rule: twice
    // the larger distance from the axis, and at least 0.9 em.
    let target = (2.0 * delta).max(0.9 * size);
    let mut out = MathBox::default();
    let mut x = 0.0;
    if let Some(ch) = beg {
        let fence = stretch_glyph(font, ch, target, size, axis - target / 2.0, grow);
        let w = fence.width;
        // Center a grown fence on the axis. `stretch_glyph` plants the
        // ink bottom at `bottom_y`; for a fence that bottom is
        // `axis - target/2`, which is the centered position when the
        // ink is `target` tall. A shorter base glyph (grow off, or no
        // variant) is recentered below.
        let fence = center_fence(font, fence, axis);
        append(&mut out, fence, x, 0.0);
        x += w;
    }
    for (i, item) in items.into_iter().enumerate() {
        if i > 0
            && let Some(ch) = sep
        {
            let fence = center_fence(
                font,
                stretch_glyph(font, ch, target, size, axis - target / 2.0, grow),
                axis,
            );
            let w = fence.width;
            append(&mut out, fence, x, 0.0);
            x += w;
        }
        let w = item.width;
        append(&mut out, item, x, 0.0);
        x += w;
    }
    if let Some(ch) = end {
        let fence = center_fence(
            font,
            stretch_glyph(font, ch, target, size, axis - target / 2.0, grow),
            axis,
        );
        let w = fence.width;
        append(&mut out, fence, x, 0.0);
        x += w;
    }
    out.width = x;
    fit(&mut out, font);
    out
}

fn scripts(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
    pre: bool,
) -> MathBox {
    let script_size = size * 0.65;
    let base = child(dom, node, "e")
        .map(|n| layout(dom, n, font, size, display, depth))
        .unwrap_or_default();
    let sub = child(dom, node, "sub").map(|n| layout(dom, n, font, script_size, display, depth));
    let sup = child(dom, node, "sup").map(|n| layout(dom, n, font, script_size, display, depth));
    let sub_w = sub.as_ref().map(|s| s.width).unwrap_or(0.0);
    let sup_w = sup.as_ref().map(|s| s.width).unwrap_or(0.0);
    let script_w = sub_w.max(sup_w);
    let base_w = base.width;
    let mut out = MathBox::default();
    let (base_x, script_x) = if pre { (script_w, 0.0) } else { (0.0, base_w) };
    append(&mut out, base, base_x, 0.0);
    if let Some(sub) = sub {
        append(&mut out, sub, script_x, -size * 0.15);
    }
    if let Some(sup) = sup {
        append(&mut out, sup, script_x, size * 0.35);
    }
    out.width = base_w + script_w;
    fit(&mut out, font);
    out
}

fn nary(dom: &Dom, node: NodeId, font: &MathFont, size: f32, display: bool, depth: u32) -> MathBox {
    nary_box(dom, node, font, size, display, depth)
}

/// Word's display n-ary operator: the ink of the big operator Cambria
/// Math draws at 12 pt measures 22.88 pt, 1.909 em of the text size.
/// The face's own operator is scaled up to that height.
const DISPLAY_OPERATOR_EM: f32 = 1.909;

/// A display n-ary operator is this many times as tall as the operator
/// Word draws inline. Cambria Math's integral is 2218 units tall as
/// text and 4406 units tall as a display operator (1.99 times), its sum
/// sign 1861 units and 3911 units (2.10 times), its union 1557 units
/// and 3948 units (2.54 times).
pub(crate) const DISPLAY_OPERATOR_FACTOR: f32 = 1.5;

/// The clearance between a n-ary operator and the limit beside it.
const LIMIT_GAP: f32 = 0.2;

/// The n-ary operator's character. No `m:chr` means the integral sign;
/// an empty `m:chr` means no operator at all.
fn nary_char(dom: &Dom, node: NodeId) -> String {
    let Some(el) = child(dom, node, "naryPr").and_then(|pr| child(dom, pr, "chr")) else {
        return "\u{222B}".to_string();
    };
    match val_of(dom, el) {
        Some("") => String::new(),
        Some(v) => v.to_string(),
        None => "\u{222B}".to_string(),
    }
}

/// Whether the limits sit above and below the operator. `m:limLoc`
/// decides; without it Word stacks the limits of a sum-like operator
/// in a display equation and puts every other operator's limits beside
/// it, as scripts.
fn limits_stacked(dom: &Dom, node: NodeId, chr: &str, display: bool) -> bool {
    let loc = child(dom, node, "naryPr")
        .and_then(|pr| child(dom, pr, "limLoc"))
        .and_then(|l| val_of(dom, l));
    match loc {
        Some(v) if v.eq_ignore_ascii_case("undOvr") => true,
        Some(v) if v.eq_ignore_ascii_case("subSup") => false,
        _ => display && matches!(chr, "\u{2211}" | "\u{220F}" | "\u{22C3}"),
    }
}

/// The operator glyph, at display size in a display equation. The
/// face's own operator is scaled up to Word's display operator height;
/// a face whose operator is already that tall keeps its size.
fn nary_operator(font: &MathFont, chr: &str, size: f32, display: bool) -> MathBox {
    let plain = text_run(font, chr, true, size);
    if !display || chr.is_empty() {
        return plain;
    }
    // Word draws the display operator with the font's MATH variant: the
    // first one that reaches the display operator height. The variant is
    // drawn at the equation's own size; the operator is not scaled up.
    if let Some(base) = chr.chars().next().and_then(|c| font.glyph_id(c)) {
        let target = font.display_operator_target(base);
        if let Some(variant) = font.display_variant(base, target)
            && variant != base
        {
            return text_run_gid(font, variant, chr, size);
        }
    }
    // A face with no MATH table has no variant: scale the operator up to
    // Word's display operator height.
    let ink = plain
        .glyphs
        .iter()
        .map(|g| {
            let m = font.glyph(g.gid);
            font.scale(m.height() + m.depth(), size)
        })
        .fold(0.0_f32, f32::max);
    let want = size * DISPLAY_OPERATOR_EM;
    if ink <= 0.0 || ink >= want {
        return plain;
    }
    text_run(font, chr, true, size * (want / ink))
}

/// One n-ary operator, its limits and its operand, as one box.
fn nary_box(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let pr = child(dom, node, "naryPr");
    let chr = nary_char(dom, node);
    let script = size * font.constants().script_percent;
    let hidden = |local: &str| pr.is_some_and(|p| flag_on(dom, p, local));
    let operator = nary_operator(font, &chr, size, display);
    let sub = if hidden("subHide") {
        None
    } else {
        child(dom, node, "sub").map(|n| layout(dom, n, font, script, display, depth))
    };
    let sup = if hidden("supHide") {
        None
    } else {
        child(dom, node, "sup").map(|n| layout(dom, n, font, script, display, depth))
    };
    let body = child(dom, node, "e")
        .map(|n| layout(dom, n, font, size, display, depth))
        .unwrap_or_default();
    let stacked = limits_stacked(dom, node, &chr, display);
    let op_w = operator.width;
    let op_asc = operator.ascent;
    let op_desc = operator.descent;
    let op_glyphs = operator.glyphs.len();
    let gap = size * LIMIT_GAP;
    let mut out = MathBox::default();
    // An empty m:chr leaves no operator: the limits then stack around
    // the operand.
    let empty = operator.glyphs.is_empty();
    // The width the limits need: with no operator they keep a column of
    // their own and the operand sits under it.
    let limit_w = sub
        .as_ref()
        .map(|s| s.width)
        .unwrap_or(0.0)
        .max(sup.as_ref().map(|s| s.width).unwrap_or(0.0));
    let x = if stacked {
        // The limits stack above and below the operator, centred on it.
        append(&mut out, operator, 0.0, 0.0);
        let (centre, asc, desc) = if empty {
            (limit_w, body.ascent, body.descent)
        } else {
            (op_w, op_asc, op_desc)
        };
        if let Some(sub) = sub {
            let sx = ((centre - sub.width) / 2.0).max(0.0);
            // The lower limit's ink starts at the operator's ink bottom.
            let dy = -(desc + sub.ascent);
            append(&mut out, sub, sx, dy);
        }
        if let Some(sup) = sup {
            let sx = ((centre - sup.width) / 2.0).max(0.0);
            let dy = asc + gap + sup.descent;
            append(&mut out, sup, sx, dy);
        }
        if empty { limit_w } else { op_w }
    } else {
        // The limits are scripts at the right of the operator. With no
        // operator they take the operand's height, as the stacked
        // limits do, so the upper one stays above the lower one.
        append(&mut out, operator, 0.0, 0.0);
        let (asc, desc) = if empty {
            (body.ascent, body.descent)
        } else {
            (op_asc, op_desc)
        };
        let mut scripts: f32 = 0.0;
        if let Some(sub) = sub {
            // The lower limit's baseline sits a little under the
            // operator's ink bottom.
            let dy = -(desc + gap / 2.0);
            scripts = scripts.max(sub.width);
            append(&mut out, sub, op_w, dy);
        }
        if let Some(sup) = sup {
            // The upper limit's baseline sits a little under the
            // operator's ink top, as Word draws it.
            let dy = asc - gap;
            scripts = scripts.max(sup.width);
            append(&mut out, sup, op_w, dy);
        }
        op_w + scripts
    };
    let body_w = body.width;
    if stacked && empty {
        // The operand sits under the limits, centred on their column.
        let body_x = ((limit_w - body_w) / 2.0).max(0.0);
        append(&mut out, body, body_x, 0.0);
        out.width = limit_w.max(body_w);
    } else {
        append(&mut out, body, x, 0.0);
        out.width = x + body_w;
    }
    fit(&mut out, font);
    // The big operator overflows the line, as Word's does: the line
    // keeps the operator's own font size, and only the limits raise it.
    let mut ascent = 0.0_f32;
    let mut descent = 0.0_f32;
    for (i, glyph) in out.glyphs.iter().enumerate() {
        let m = font.glyph(glyph.gid);
        let face = if i < op_glyphs { size } else { glyph.size };
        ascent = ascent.max(glyph.y + font.scale(m.height(), face));
        descent = descent.max(font.scale(m.depth(), face) - glyph.y);
    }
    for strut in &out.struts {
        ascent = ascent.max(strut.top);
        descent = descent.max(-strut.bottom);
    }
    out.ascent = ascent;
    out.descent = descent;
    out
}

fn math_run(dom: &Dom, node: NodeId, font: &MathFont, size: f32) -> MathBox {
    let upright = super::math_run_upright(dom, node) != Some(false);
    text_run(font, &text_in(dom, node), upright, size)
}

fn text_in(dom: &Dom, node: NodeId) -> String {
    let mut out = String::new();
    collect_text(dom, node, &mut out);
    out
}

fn collect_text(dom: &Dom, node: NodeId, out: &mut String) {
    if let Some(t) = dom.text_value(node) {
        out.push_str(t);
        return;
    }
    for i in 0..dom.child_count(node) {
        collect_text(dom, dom.child_at(node, i), out);
    }
}

/// One glyph, drawn at the given size: the operator the font's MATH
/// table gives for a display equation.
fn text_run_gid(font: &MathFont, gid: u16, text: &str, size: f32) -> MathBox {
    let mut out = MathBox::default();
    out.glyphs.push(MathGlyph {
        text: text.to_string(),
        gid,
        x: 0.0,
        y: 0.0,
        size,
    });
    out.width = font.scale(font.glyph(gid).advance, size);
    fit(&mut out, font);
    out
}

fn text_run(font: &MathFont, text: &str, upright: bool, size: f32) -> MathBox {
    let mapped: String = text.chars().map(super::math_italic).collect();
    // The collector's rule: the whole run stays ASCII when the face
    // lacks any letter it would map to.
    let show_mapped = !upright && super::math_alphanumerics_cover(text, &mapped);
    text_run_mapped(font, text, &mapped, show_mapped, size)
}

/// A run's text, with the mathematical italic letters the face covers.
fn text_run_mapped(
    font: &MathFont,
    text: &str,
    mapped: &str,
    show_mapped: bool,
    size: f32,
) -> MathBox {
    let mut out = MathBox::default();
    let mut x = 0.0;
    for (shown, orig) in mapped.chars().zip(text.chars()) {
        let shown = if show_mapped { shown } else { orig };
        let gid = font
            .glyph_id(shown)
            .or_else(|| font.glyph_id(orig))
            .unwrap_or(0);
        let adv = font.scale(font.glyph(gid).advance, size);
        out.glyphs.push(MathGlyph {
            text: shown.to_string(),
            gid,
            x,
            y: 0.0,
            size,
        });
        x += adv;
    }
    out.width = x;
    fit(&mut out, font);
    out
}

/// A phantom: an invisible placeholder that keeps its space. Word
/// paints nothing for a phantom whose m:show is off but keeps the
/// width, and m:zeroWid, m:zeroAsc and m:zeroDesc zero those
/// dimensions. m:transp changes nothing.
fn phantom(
    dom: &Dom,
    node: NodeId,
    font: &MathFont,
    size: f32,
    display: bool,
    depth: u32,
) -> MathBox {
    let pr = child(dom, node, "phantPr");
    let mut out = child(dom, node, "e")
        .map(|n| layout(dom, n, font, size, display, depth))
        .unwrap_or_default();
    let hidden = show_off(dom, pr);
    if hidden {
        out.glyphs.clear();
        out.rules.clear();
        out.struts.clear();
    }
    // The flags zero the space a hidden phantom inside keeps too: its
    // strut would otherwise give it back to the box around (#441 review).
    if pr.is_some_and(|p| flag_on(dom, p, "zeroWid")) {
        out.width = 0.0;
        for s in &mut out.struts {
            s.x = 0.0;
            s.w = 0.0;
        }
    }
    if pr.is_some_and(|p| flag_on(dom, p, "zeroAsc")) {
        out.ascent = 0.0;
        for s in &mut out.struts {
            s.top = s.top.min(0.0);
        }
    }
    if pr.is_some_and(|p| flag_on(dom, p, "zeroDesc")) {
        out.descent = 0.0;
        for s in &mut out.struts {
            s.bottom = s.bottom.max(0.0);
        }
    }
    if hidden {
        // Nothing paints, but the box around the phantom measures the
        // space it keeps (a hidden numerator keeps the fraction's height).
        out.struts.push(MathStrut {
            x: 0.0,
            top: out.ascent,
            bottom: -out.descent,
            w: out.width,
        });
    }
    out
}

/// Whether a phantom hides its content. An absent m:show shows it, and
/// so does an m:show without a value: a present on/off element is on
/// unless its value is 0, off or false.
fn show_off(dom: &Dom, pr: Option<NodeId>) -> bool {
    let Some(pr) = pr else {
        return false;
    };
    if child(dom, pr, "show").is_none() {
        return false;
    }
    !flag_on(dom, pr, "show")
}

/// A delimiter character. Absent element → `default`. Empty `m:val` → nothing.
fn fence_char(dom: &Dom, pr: Option<NodeId>, local: &str, default: char) -> Option<char> {
    let Some(pr) = pr else {
        return Some(default);
    };
    let Some(el) = child(dom, pr, local) else {
        return Some(default);
    };
    match val_of(dom, el) {
        Some("") => None,
        Some(v) => v.chars().next(),
        None => Some(default),
    }
}

/// Vertical glyph, ink bottom at `bottom_y`. `grow` false keeps the base
/// glyph. A base glyph with no variants is scaled up to `target` pt.
fn stretch_glyph(
    font: &MathFont,
    ch: char,
    target: f32,
    size: f32,
    bottom_y: f32,
    grow: bool,
) -> MathBox {
    let Some(base) = font.glyph_id(ch) else {
        let mut out = text_run(font, &ch.to_string(), true, size);
        for g in &mut out.glyphs {
            g.y += bottom_y;
        }
        fit(&mut out, font);
        return out;
    };
    let label = ch.to_string();
    if !grow {
        return place_single(font, base, size, bottom_y, &label, false, target);
    }
    let upem = font.units_per_em();
    let target_units = if size > 0.0 {
        target / size * upem
    } else {
        0.0
    };
    match font.stretch_vertical(base, target_units) {
        Stretch::Single(gid) => {
            place_single(font, gid, size, bottom_y, &label, gid == base, target)
        }
        Stretch::Assembly { parts, overlap } => {
            assemble(font, &parts, overlap, target, size, bottom_y, &label)
        }
    }
}

fn place_single(
    font: &MathFont,
    gid: u16,
    size: f32,
    bottom_y: f32,
    label: &str,
    may_scale: bool,
    target: f32,
) -> MathBox {
    let m = font.glyph(gid);
    let natural = font.scale(m.height() + m.depth(), size);
    let draw = if may_scale && natural > 0.0 && natural + 0.01 < target {
        size * (target / natural)
    } else {
        size
    };
    let drawn = font.glyph(gid);
    // Ink bottom at `bottom_y`: baseline sits `-y_min` above that bottom.
    let baseline = bottom_y - font.scale(drawn.y_min, draw);
    let mut out = MathBox::default();
    out.glyphs.push(MathGlyph {
        text: label.to_string(),
        gid,
        x: 0.0,
        y: baseline,
        size: draw,
    });
    out.width = font.scale(drawn.advance, draw);
    fit(&mut out, font);
    out
}

/// Stack assembly parts bottom to top. The first glyph keeps `label`;
/// extenders carry an empty string so the text layer has one character.
fn assemble(
    font: &MathFont,
    parts: &[super::math_font::AssemblyPart],
    overlap: f32,
    height: f32,
    size: f32,
    bottom_y: f32,
    label: &str,
) -> MathBox {
    let ov = font.scale(overlap, size);
    let fixed: f32 = parts
        .iter()
        .filter(|p| !p.extender)
        .map(|p| font.scale(p.full_advance, size))
        .sum();
    let n_ext = parts.iter().filter(|p| p.extender).count().max(1) as f32;
    let ext_adv = parts
        .iter()
        .find(|p| p.extender)
        .map(|p| font.scale(p.full_advance, size))
        .unwrap_or(0.0);
    let need = (height - fixed + ov * (parts.len() as f32)).max(0.0);
    let reps = if ext_adv > ov {
        ((need / (ext_adv - ov)).ceil() as usize / n_ext as usize).max(1)
    } else {
        1
    };
    let mut out = MathBox::default();
    let mut y = bottom_y;
    let mut labeled = false;
    for part in parts {
        let count = if part.extender { reps } else { 1 };
        for _ in 0..count {
            let m = font.glyph(part.gid);
            let baseline = y - font.scale(m.y_min, size);
            let text = if labeled {
                String::new()
            } else {
                labeled = true;
                label.to_string()
            };
            out.glyphs.push(MathGlyph {
                text,
                gid: part.gid,
                x: 0.0,
                y: baseline,
                size,
            });
            out.width = out.width.max(font.scale(m.advance, size));
            y += font.scale(part.full_advance, size) - ov;
        }
    }
    fit(&mut out, font);
    out
}

/// A fence planted with its ink bottom at `axis - target/2` is already
/// centered when it reached `target`. A shorter glyph (grow off, or no
/// variant tall enough) is moved so its ink center sits on the axis.
fn center_fence(font: &MathFont, mut fence: MathBox, axis: f32) -> MathBox {
    let Some(g) = fence.glyphs.first() else {
        return fence;
    };
    let m = font.glyph(g.gid);
    let top = g.y + font.scale(m.height(), g.size);
    let bot = g.y - font.scale(m.depth(), g.size);
    // An assembly's center is the center of every part, not the first.
    let (top, bot) = fence.glyphs.iter().fold((top, bot), |(t, b), g| {
        let m = font.glyph(g.gid);
        (
            t.max(g.y + font.scale(m.height(), g.size)),
            b.min(g.y - font.scale(m.depth(), g.size)),
        )
    });
    let mid = (top + bot) / 2.0;
    let dy = axis - mid;
    if dy.abs() > 0.01 {
        for g in &mut fence.glyphs {
            g.y += dy;
        }
    }
    fit(&mut fence, font);
    fence
}

fn fit(b: &mut MathBox, font: &MathFont) {
    // A negative radical kern pulls the sign left of x = 0. Shift the box
    // so its ink starts at 0; the width is the right edge after that.
    let mut min_x = 0.0_f32;
    for g in &b.glyphs {
        min_x = min_x.min(g.x);
    }
    for r in &b.rules {
        min_x = min_x.min(r.x);
    }
    for s in &b.struts {
        min_x = min_x.min(s.x);
    }
    if min_x < 0.0 {
        for g in &mut b.glyphs {
            g.x -= min_x;
        }
        for r in &mut b.rules {
            r.x -= min_x;
        }
        for s in &mut b.struts {
            s.x -= min_x;
        }
    }
    let mut asc = 0.0_f32;
    let mut desc = 0.0_f32;
    let mut right = 0.0_f32;
    for g in &b.glyphs {
        let m = font.glyph(g.gid);
        let top = g.y + font.scale(m.height(), g.size);
        let bot = g.y - font.scale(m.depth(), g.size);
        asc = asc.max(top);
        desc = desc.max(-bot);
        right = right.max(g.x + font.scale(m.advance, g.size));
    }
    for r in &b.rules {
        asc = asc.max(r.y_top);
        desc = desc.max(-(r.y_top - r.thickness));
        right = right.max(r.x + r.w);
    }
    for s in &b.struts {
        asc = asc.max(s.top);
        desc = desc.max(-s.bottom);
        right = right.max(s.x + s.w);
    }
    b.ascent = asc;
    b.descent = desc;
    b.width = b.width.max(right);
}

#[cfg(test)]
mod tests {
    use super::super::math_font::MathFont;
    use super::*;

    const SIZE: f32 = 12.0;
    const STIX: &[u8] = include_bytes!("../../../../tests/fixtures/fonts/STIXTwoMath.otf");

    const BAR: &str = r#"<m:f><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>"#;
    const RAD: &str = r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad>"#;
    const DEG: &str = r#"<m:rad><m:deg><m:r><m:t>3</m:t></m:r></m:deg><m:e><m:r><m:t>x</m:t></m:r></m:e></m:rad>"#;

    fn stix() -> MathFont {
        MathFont::from_bytes(STIX).expect("STIX Two Math")
    }

    fn lay(font: &MathFont, display: bool, omml: &str) -> MathBox {
        layout_omml(font, SIZE, display, omml)
    }

    /// Mathematical italic, the character Word puts in the text layer.
    fn italic(c: char) -> char {
        match c {
            'h' => '\u{210E}',
            'a'..='z' => char::from_u32(0x1D44E + (c as u32 - 'a' as u32)).unwrap(),
            'A'..='Z' => char::from_u32(0x1D434 + (c as u32 - 'A' as u32)).unwrap(),
            _ => c,
        }
    }

    fn glyph(b: &MathBox, ascii: char) -> &MathGlyph {
        let want = italic(ascii);
        b.glyphs
            .iter()
            .find(|g| g.text.contains(want))
            .unwrap_or_else(|| panic!("no {want:?} in {b:?}; layout returned an empty box"))
    }

    fn radical(b: &MathBox) -> &MathGlyph {
        b.glyphs
            .iter()
            .find(|g| g.text.contains('\u{221A}'))
            .unwrap_or_else(|| panic!("no radical sign in {b:?}; layout returned an empty box"))
    }

    fn opening(b: &MathBox) -> &MathGlyph {
        b.glyphs
            .iter()
            .find(|g| g.text.contains('('))
            .expect("opening delimiter")
    }

    fn span(font: &MathFont, g: &MathGlyph) -> (f32, f32) {
        let m = font.glyph(g.gid);
        let top = g.y + font.scale(m.height(), g.size);
        let bot = g.y - font.scale(m.depth(), g.size);
        (top, bot)
    }

    const X: &str = r#"<m:e><m:r><m:t>x</m:t></m:r></m:e>"#;
    const SUB: &str = r#"<m:sub><m:r><m:t>i</m:t></m:r></m:sub>"#;
    const SUP: &str = r#"<m:sup><m:r><m:t>n</m:t></m:r></m:sup>"#;

    #[test]
    fn math_layout_sub_and_superscripts_sit_right_of_the_base() {
        let font = stix();
        let b = lay(
            &font,
            false,
            &format!("<m:sSubSup>{X}{SUB}{SUP}</m:sSubSup>"),
        );
        let (x, i, n) = (glyph(&b, 'x'), glyph(&b, 'i'), glyph(&b, 'n'));
        assert!(i.x > x.x && n.x > x.x, "{b:?}");
        assert!(i.y < x.y && n.y > x.y, "{b:?}");
        assert!(i.size < x.size, "{b:?}");
        let sup_only = lay(&font, false, &format!("<m:sSup>{X}{SUP}</m:sSup>"));
        assert!(glyph(&sup_only, 'n').y > 0.0, "{sup_only:?}");
        let sub_only = lay(&font, false, &format!("<m:sSub>{X}{SUB}</m:sSub>"));
        assert!(glyph(&sub_only, 'i').y < 0.0, "{sub_only:?}");
    }

    #[test]
    fn math_layout_prescripts_sit_left_of_the_base() {
        let font = stix();
        let b = lay(&font, false, &format!("<m:sPre>{SUB}{SUP}{X}</m:sPre>"));
        let (x, i, n) = (glyph(&b, 'x'), glyph(&b, 'i'), glyph(&b, 'n'));
        assert!(i.x < x.x && n.x < x.x, "{b:?}");
        assert!(b.width > 0.0);
        // A script with no base still has a width.
        let bare = lay(&font, false, &format!("<m:sSup>{SUP}</m:sSup>"));
        assert!(bare.width > 0.0, "{bare:?}");
    }

    #[test]
    fn math_layout_nary_puts_its_operator_first_and_limits_around_it() {
        let font = stix();
        let b = lay(
            &font,
            true,
            &format!(r#"<m:nary><m:naryPr><m:chr m:val="∑"/></m:naryPr>{SUB}{SUP}{X}</m:nary>"#),
        );
        let op = b
            .glyphs
            .iter()
            .find(|g| g.text.contains('∑'))
            .expect("operator");
        let (x, i, n) = (glyph(&b, 'x'), glyph(&b, 'i'), glyph(&b, 'n'));
        assert!(op.x < i.x && i.x < x.x, "{b:?}");
        assert!(i.y < 0.0 && n.y > 0.0 && x.y == 0.0, "{b:?}");
        // No `m:chr`: the integral sign, as Word draws it.
        let plain = lay(&font, false, &format!("<m:nary>{X}</m:nary>"));
        assert!(
            plain.glyphs.iter().any(|g| g.text.contains('\u{222B}')),
            "{plain:?}"
        );
        // An empty `m:chr`: no operator glyph at all.
        let bare = lay(
            &font,
            false,
            &format!(r#"<m:nary><m:naryPr><m:chr m:val=""/></m:naryPr>{X}</m:nary>"#),
        );
        assert_eq!(bare.glyphs.len(), 1, "{bare:?}");
    }

    #[test]
    fn math_layout_nary_draws_the_display_operator_with_the_fonts_math_variant() {
        let font = stix();
        let base = font.glyph_id('\u{2211}').expect("the sum sign");
        let omml = "<m:nary><m:naryPr><m:chr m:val=\"\u{2211}\"/></m:naryPr>\
             <m:e><m:r><m:t>x</m:t></m:r></m:e></m:nary>";
        let inline = lay(&font, false, omml);
        let display = lay(&font, true, omml);
        let op = |b: &MathBox| {
            b.glyphs
                .iter()
                .find(|g| g.text.contains('\u{2211}'))
                .expect("the operator")
                .clone()
        };
        // The inline operator is the operator itself.
        assert_eq!(op(&inline).gid, base, "{inline:?}");
        // The display operator is the font's MATH variant, drawn at the
        // equation's own size: Word does not scale the operator up.
        let variants = font.vertical_variants(base);
        assert!(!variants.is_empty(), "the face has MATH variants");
        assert_ne!(op(&display).gid, base, "the display operator is a variant");
        assert_eq!(
            op(&display).size,
            SIZE,
            "the variant is drawn at the base size"
        );
        let chosen = font
            .display_variant(base, font.display_operator_target(base))
            .expect("a variant reaches the target");
        assert_eq!(op(&display).gid, chosen, "{display:?}");
        // The variant is taller than the operator Word draws inline.
        let plain_ink = font.scale(font.glyph(base).height() + font.glyph(base).depth(), SIZE);
        let tall_ink = font.scale(
            font.glyph(chosen).height() + font.glyph(chosen).depth(),
            SIZE,
        );
        assert!(tall_ink > plain_ink, "{tall_ink} is not above {plain_ink}");
    }

    #[test]
    fn math_layout_nary_with_an_empty_character_keeps_its_limits_off_the_operand() {
        let font = stix();
        let omml = r#"<m:nary><m:naryPr><m:chr m:val=""/><m:limLoc m:val="undOvr"/></m:naryPr>             <m:sub><m:r><m:t>a</m:t></m:r></m:sub><m:sup><m:r><m:t>b</m:t></m:r></m:sup>             <m:e><m:r><m:t>x</m:t></m:r></m:e></m:nary>"#;
        let b = lay(&font, true, omml);
        let x = glyph(&b, 'x');
        let a = glyph(&b, 'a');
        let bb = glyph(&b, 'b');
        // The limits sit above and below the operand, not on it.
        assert!(
            bb.y > x.y,
            "the upper limit is not above the operand: {b:?}"
        );
        assert!(a.y < x.y, "the lower limit is not below the operand: {b:?}");
        // And they do not overlap it: the limits clear its ink.
        let (_, bbot) = span(&font, bb);
        let (xtop, xbot) = span(&font, x);
        assert!(
            bbot > xtop,
            "the upper limit is not clear of the operand: {b:?}"
        );
        let (_, abot) = span(&font, a);
        assert!(
            abot < xbot,
            "the lower limit is not clear of the operand: {b:?}"
        );
    }

    #[test]
    fn math_layout_nary_with_an_empty_character_keeps_its_scripts_apart() {
        // Review of #377: with no operator, subSup scripts take the
        // operand's height as the stacked limits do: the upper one sits
        // above the baseline and above the lower one.
        let font = stix();
        let omml = r#"<m:nary><m:naryPr><m:chr m:val=""/><m:limLoc m:val="subSup"/></m:naryPr><m:sub><m:r><m:t>a</m:t></m:r></m:sub><m:sup><m:r><m:t>b</m:t></m:r></m:sup><m:e><m:r><m:t>x</m:t></m:r></m:e></m:nary>"#;
        for display in [false, true] {
            let b = lay(&font, display, omml);
            let (a, bb, x) = (glyph(&b, 'a'), glyph(&b, 'b'), glyph(&b, 'x'));
            assert!(bb.y > 0.0, "the upper script is above the baseline: {b:?}");
            assert!(a.y < 0.0, "the lower script is below the baseline: {b:?}");
            assert!(bb.y > a.y, "the upper script is above the lower: {b:?}");
            assert!(x.x >= bb.x && x.x >= a.x, "the scripts come first: {b:?}");
        }
    }

    #[test]
    fn math_layout_linear_and_skewed_fractions_lay_out_in_a_row() {
        let font = stix();
        for kind in ["lin", "skw"] {
            let b = lay(
                &font,
                false,
                &format!(
                    r#"<m:f><m:fPr><m:type m:val="{kind}"/></m:fPr><m:num><m:r><m:t>a</m:t></m:r></m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>"#
                ),
            );
            let (a, bb) = (glyph(&b, 'a'), glyph(&b, 'b'));
            assert_eq!(a.y, bb.y, "{kind}: {b:?}");
            assert!(bb.x > a.x, "{kind}: {b:?}");
            assert!(b.rules.is_empty(), "{kind}: {b:?}");
        }
    }

    #[test]
    fn math_layout_stops_at_its_depth_limit() {
        let font = stix();
        let deep = format!(
            "{}<m:r><m:t>x</m:t></m:r>{}",
            "<m:d><m:e>".repeat(80),
            "</m:e></m:d>".repeat(80)
        );
        let b = lay(&font, false, &deep);
        assert!(
            !b.glyphs.iter().any(|g| g.text.contains(italic('x'))),
            "{b:?}"
        );
        let shallow = format!(
            "{}<m:r><m:t>x</m:t></m:r>{}",
            "<m:d><m:e>".repeat(3),
            "</m:e></m:d>".repeat(3)
        );
        glyph(&lay(&font, false, &shallow), 'x');
    }

    #[test]
    fn math_layout_empty_delimiter_characters_draw_nothing() {
        let font = stix();
        let b = lay(
            &font,
            false,
            &format!(r#"<m:d><m:dPr><m:begChr m:val=""/><m:endChr m:val="]"/></m:dPr>{X}</m:d>"#),
        );
        assert!(!b.glyphs.iter().any(|g| g.text.contains('(')), "{b:?}");
        assert!(b.glyphs.iter().any(|g| g.text.contains(']')), "{b:?}");
        assert!(!b.glyphs.iter().any(|g| g.text.contains(')')), "{b:?}");
    }

    #[test]
    fn math_layout_bar_fraction_puts_the_rule_on_the_axis() {
        let font = stix();
        let b = lay(&font, true, BAR);
        let rule = b.rules.first().expect("bar fraction has a rule");
        let axis = font.scale(font.constants().axis_height, SIZE);
        let center = rule.y_top - rule.thickness / 2.0;
        assert!(
            (center - axis).abs() < 0.05,
            "rule center {center} is not the axis {axis}"
        );
        let num = glyph(&b, 'a');
        let den = glyph(&b, 'b');
        assert!(
            num.y > rule.y_top,
            "numerator baseline {} is not above the rule {}",
            num.y,
            rule.y_top
        );
        assert!(
            den.y < rule.y_top - rule.thickness,
            "denominator baseline {} is not below the rule",
            den.y
        );
        let piece = |g: &MathGlyph| font.scale(font.glyph(g.gid).advance, g.size);
        assert!(
            rule.w + 0.01 >= piece(num),
            "rule narrower than the numerator"
        );
        assert!(
            rule.w + 0.01 >= piece(den),
            "rule narrower than the denominator"
        );
        assert!(
            (num.size - SIZE).abs() < 0.05,
            "display numerator stays at the base size, got {}",
            num.size
        );
    }

    #[test]
    fn math_layout_inline_fraction_shrinks_numerator_and_denominator() {
        let font = stix();
        let b = lay(&font, false, BAR);
        let num = glyph(&b, 'a');
        let want = SIZE * font.constants().script_percent;
        assert!(
            (num.size - want).abs() < 0.05,
            "inline numerator {} is not script size {want}",
            num.size
        );
    }

    #[test]
    fn math_layout_radical_rule_clears_the_body() {
        let font = stix();
        let b = lay(&font, false, RAD);
        let sign = radical(&b);
        let body = glyph(&b, 'x');
        assert!(sign.x < body.x, "radical sign is not left of the body");
        let rule = b.rules.first().expect("radical has a rule");
        let (body_top, _) = span(&font, body);
        let gap = font.scale(font.constants().radical_vertical_gap, SIZE);
        let bottom = rule.y_top - rule.thickness;
        assert!(
            bottom + 0.05 >= body_top + gap,
            "rule bottom {bottom} is under body top {body_top} plus gap {gap}"
        );
    }

    #[test]
    fn math_layout_radical_degree_sits_above_and_left() {
        let font = stix();
        let b = lay(&font, false, DEG);
        let sign = radical(&b);
        let body = glyph(&b, 'x');
        let deg = b
            .glyphs
            .iter()
            .find(|g| g.text.contains('3'))
            .expect("degree");
        // The font's after-kern is negative: the degree tucks into the
        // surd, so its origin can sit to the right of the sign's origin.
        // What Word shows is the degree above the body and left of it,
        // with that kern between the degree's right edge and the sign.
        let deg_w = font.scale(font.glyph(deg.gid).advance, deg.size);
        let ka = font.scale(font.constants().radical_kern_after_degree, SIZE);
        let gap = sign.x - (deg.x + deg_w);
        assert!(
            (gap - ka).abs() < 0.05,
            "gap {gap} from the degree to the radical is not the font's after-kern {ka}"
        );
        assert!(deg.x < body.x, "degree is not left of the radicand");
        assert!(deg.y > body.y, "degree is not above the body baseline");
    }

    #[test]
    fn math_layout_delimiters_grow_to_cover_a_fraction() {
        let font = stix();
        let inner = lay(&font, true, BAR);
        let wrapped = format!("<m:d><m:e>{BAR}</m:e></m:d>");
        let short = lay(
            &font,
            true,
            r#"<m:d><m:e><m:r><m:t>x</m:t></m:r></m:e></m:d>"#,
        );
        let tall = lay(&font, true, &wrapped);
        let short_span = {
            let (top, bot) = span(&font, opening(&short));
            top - bot
        };
        let tall_g = opening(&tall);
        let (top, bot) = span(&font, tall_g);
        assert!(
            top - bot > short_span + 0.5,
            "fence around a fraction ({}) is not taller than the fence around x ({short_span})",
            top - bot
        );
        assert!(
            top + 0.05 >= inner.ascent,
            "fence top {top} does not cover the fraction ascent {}",
            inner.ascent
        );
        assert!(
            bot - 0.05 <= -inner.descent,
            "fence bottom {bot} does not cover the fraction descent {}",
            inner.descent
        );
    }

    #[test]
    fn math_layout_delimiters_cover_a_nobar_stack() {
        // word2007's binomial is m:d around m:f type=noBar. The stack
        // keeps today's shifts. The fences still have to cover it.
        let font = stix();
        let omml = r#"<m:d><m:e><m:f><m:fPr><m:type m:val="noBar"/></m:fPr><m:num><m:r><m:t>n</m:t></m:r></m:num><m:den><m:r><m:t>k</m:t></m:r></m:den></m:f></m:e></m:d>"#;
        let b = lay(&font, true, omml);
        let open = opening(&b);
        let (top, bot) = span(&font, open);
        let num = glyph(&b, 'n');
        let den = glyph(&b, 'k');
        let (num_top, _) = span(&font, num);
        let (_, den_bot) = span(&font, den);
        assert!(
            top + 0.05 >= num_top,
            "fence top {top} does not cover the numerator {num_top}"
        );
        assert!(
            bot - 0.05 <= den_bot,
            "fence bottom {bot} does not cover the denominator {den_bot}"
        );
        assert!(
            b.rules.is_empty(),
            "a noBar stack inside a delimiter has no fraction bar"
        );
    }

    #[test]
    fn math_layout_nests_a_fraction_in_a_radical_in_brackets() {
        let font = stix();
        let omml = format!(
            r#"<m:d><m:e><m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e>{BAR}</m:e></m:rad></m:e></m:d>"#
        );
        let b = lay(&font, true, &omml);
        assert!(
            b.rules.len() >= 2,
            "nesting needs the fraction bar and the radical rule, got {}",
            b.rules.len()
        );
        let sign = radical(&b);
        let num = glyph(&b, 'a');
        let open = b
            .glyphs
            .iter()
            .find(|g| g.text.contains('('))
            .expect("opening bracket");
        let close = b
            .glyphs
            .iter()
            .find(|g| g.text.contains(')'))
            .expect("closing bracket");
        assert!(sign.x < num.x, "radical is not left of the fraction");
        assert!(
            open.x < sign.x,
            "opening bracket is not outside the radical"
        );
        assert!(
            close.x > num.x,
            "closing bracket is not outside the fraction"
        );
        assert!(b.width.is_finite() && b.ascent.is_finite() && b.descent.is_finite());
        assert!(b.glyphs.iter().all(|g| g.x.is_finite() && g.y.is_finite()));
        assert!(b.rules.iter().all(|r| r.x.is_finite() && r.w.is_finite()));
    }

    #[test]
    fn math_layout_superscript_inside_a_radical_uses_todays_script_shift() {
        let font = stix();
        let omml = r#"<m:rad><m:radPr><m:degHide m:val="1"/></m:radPr><m:deg/><m:e><m:sSup><m:e><m:r><m:t>x</m:t></m:r></m:e><m:sup><m:r><m:t>2</m:t></m:r></m:sup></m:sSup></m:e></m:rad>"#;
        let b = lay(&font, true, omml);
        let base = glyph(&b, 'x');
        let sup = b
            .glyphs
            .iter()
            .find(|g| g.text.contains('2'))
            .expect("superscript");
        assert!(
            (sup.size - SIZE * 0.65).abs() < 0.05,
            "script size {} is not 0.65 of the base",
            sup.size
        );
        assert!(
            (sup.y - base.y - SIZE * 0.35).abs() < 0.05,
            "script shift {} is not +0.35 em",
            sup.y - base.y
        );
    }

    #[test]
    fn math_layout_fallback_font_still_stacks_a_bar_fraction() {
        let font = MathFont::fallback(1000.0);
        let b = lay(&font, true, BAR);
        let rule = b.rules.first().expect("fallback fraction has a rule");
        let num = glyph(&b, 'a');
        let den = glyph(&b, 'b');
        assert!(
            num.y > rule.y_top,
            "fallback numerator is not above the bar"
        );
        assert!(
            den.y < rule.y_top - rule.thickness,
            "fallback denominator is not below the bar"
        );
    }
    /// The advance of a glyph, in points.
    fn advance(font: &MathFont, g: &MathGlyph) -> f32 {
        font.scale(font.glyph(g.gid).advance, g.size)
    }

    /// The glyph of an operator character.
    fn operator(b: &MathBox, c: char) -> &MathGlyph {
        b.glyphs
            .iter()
            .find(|g| g.text.contains(c))
            .unwrap_or_else(|| panic!("no {c:?} in {b:?}; layout returned an empty box"))
    }

    #[test]
    fn math_layout_spaces_a_binary_operator_four_eighteenths_of_an_em() {
        // Word's PDF of the math phantom panel: "a + xyz + b" at 12pt
        // puts the operator 2.97pt after the operand, about 4/18 em.
        let font = stix();
        let b = lay(
            &font,
            false,
            "<m:r><m:t>a</m:t></m:r><m:r><m:t>+</m:t></m:r><m:r><m:t>b</m:t></m:r>",
        );
        let (a, plus, bb) = (glyph(&b, 'a'), operator(&b, '+'), glyph(&b, 'b'));
        let space = SIZE * 4.0 / 18.0;
        assert!(
            (plus.x - (a.x + advance(&font, a)) - space).abs() < 0.05,
            "the operator is not 4/18 em after its operand: {b:?}"
        );
        assert!(
            (bb.x - (plus.x + advance(&font, plus)) - space).abs() < 0.05,
            "the operator is not 4/18 em before its operand: {b:?}"
        );
    }

    #[test]
    fn math_layout_spaces_an_operator_inside_a_run_of_several_characters() {
        let font = stix();
        let b = lay(&font, false, "<m:r><m:t>a+b</m:t></m:r>");
        let (a, plus, bb) = (glyph(&b, 'a'), operator(&b, '+'), glyph(&b, 'b'));
        let space = SIZE * 4.0 / 18.0;
        assert!(
            (plus.x - (a.x + advance(&font, a)) - space).abs() < 0.05,
            "the operator is not 4/18 em after its operand: {b:?}"
        );
        assert!(
            (bb.x - (plus.x + advance(&font, plus)) - space).abs() < 0.05,
            "the operator is not 4/18 em before its operand: {b:?}"
        );
    }

    #[test]
    fn math_layout_leaves_an_operator_that_opens_a_row_unary() {
        // An operator that opens a row, or follows another operator or an
        // opening bracket, is unary: it takes no space at all.
        let font = stix();
        let b = lay(
            &font,
            false,
            "<m:r><m:t>-</m:t></m:r><m:r><m:t>x</m:t></m:r>",
        );
        let (minus, x) = (operator(&b, '-'), glyph(&b, 'x'));
        assert!(
            minus.x.abs() < 0.05,
            "the leading operator does not sit at the row's edge: {b:?}"
        );
        assert!(
            (x.x - (minus.x + advance(&font, minus))).abs() < 0.05,
            "a unary operator takes no space: {b:?}"
        );
        // An operator after another operator is unary as well.
        let two = lay(
            &font,
            false,
            "<m:r><m:t>a</m:t></m:r><m:r><m:t>+</m:t></m:r><m:r><m:t>-</m:t></m:r>",
        );
        let (plus, minus) = (operator(&two, '+'), operator(&two, '-'));
        assert!(
            (minus.x - (plus.x + advance(&font, plus))).abs() < 0.05,
            "an operator after an operator takes no space: {two:?}"
        );
    }

    #[test]
    fn math_layout_spaces_a_relation_five_eighteenths_of_an_em() {
        let font = stix();
        let b = lay(
            &font,
            false,
            "<m:r><m:t>a</m:t></m:r><m:r><m:t>=</m:t></m:r><m:r><m:t>b</m:t></m:r>",
        );
        let (a, eq, bb) = (glyph(&b, 'a'), operator(&b, '='), glyph(&b, 'b'));
        let space = SIZE * 5.0 / 18.0;
        assert!(
            (eq.x - (a.x + advance(&font, a)) - space).abs() < 0.05,
            "the relation is not 5/18 em after its operand: {b:?}"
        );
        assert!(
            (bb.x - (eq.x + advance(&font, eq)) - space).abs() < 0.05,
            "the relation is not 5/18 em before its operand: {b:?}"
        );
    }

    #[test]
    fn math_layout_spaces_a_binary_operator_after_a_closing_fence() {
        // A delimiter is an operand: Word spaces "(a)+b" as it spaces
        // "a+b", 4/18 em on each side of the "+".
        let font = stix();
        let b = lay(
            &font,
            false,
            "<m:d><m:e><m:r><m:t>a</m:t></m:r></m:e></m:d><m:r><m:t>+</m:t></m:r><m:r><m:t>b</m:t></m:r>",
        );
        let (plus, bb) = (operator(&b, '+'), glyph(&b, 'b'));
        let space = SIZE * 4.0 / 18.0;
        assert!(
            (bb.x - (plus.x + advance(&font, plus)) - space).abs() < 0.05,
            "the operator after a fence is not binary: {b:?}"
        );
    }

    #[test]
    fn math_layout_leaves_an_operator_after_an_opening_bracket_unary() {
        // A bracket typed as text opens a group as m:d does: the minus of
        // "(-x)" is a sign, not a binary operator, whether the run holds
        // the whole group or the bracket stands in a run of its own.
        let font = stix();
        for omml in [
            "<m:r><m:t>(-x)</m:t></m:r>",
            "<m:r><m:t>(</m:t></m:r><m:r><m:t>-</m:t></m:r><m:r><m:t>x)</m:t></m:r>",
        ] {
            let b = lay(&font, false, omml);
            let (open, minus, x) = (operator(&b, '('), operator(&b, '-'), glyph(&b, 'x'));
            assert!(
                (minus.x - (open.x + advance(&font, open))).abs() < 0.05,
                "a sign after an opening bracket takes no space before it: {b:?}"
            );
            assert!(
                (x.x - (minus.x + advance(&font, minus))).abs() < 0.05,
                "a sign after an opening bracket takes no space after it: {b:?}"
            );
        }
        // An operator before a closing bracket has no operand after it.
        let b = lay(&font, false, "<m:r><m:t>(a+)</m:t></m:r>");
        let (plus, close) = (operator(&b, '+'), operator(&b, ')'));
        assert!(
            (close.x - (plus.x + advance(&font, plus))).abs() < 0.05,
            "an operator before a closing bracket takes no space: {b:?}"
        );
        // A bracketed group typed as text is still an operand.
        let b = lay(&font, false, "<m:r><m:t>(a)+b</m:t></m:r>");
        let (plus, bb) = (operator(&b, '+'), glyph(&b, 'b'));
        assert!(
            (bb.x - (plus.x + advance(&font, plus)) - SIZE * 4.0 / 18.0).abs() < 0.05,
            "the operator after a closed group is binary: {b:?}"
        );
    }

    #[test]
    fn math_layout_a_hidden_phantom_in_a_numerator_keeps_the_fraction_height() {
        // A phantom that shows nothing keeps its content's ascent and
        // descent: the fraction around it stands as tall as with the
        // content shown (m:phant, m:show 0; ECMA-376 22.1.2.81).
        let font = stix();
        let make = |properties: &str| {
            format!(
                "<m:f><m:num><m:phant>{properties}<m:e><m:r><m:t>x</m:t></m:r></m:e></m:phant></m:num>\
                 <m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>"
            )
        };
        let visible = lay(&font, true, &make(""));
        let hidden = lay(
            &font,
            true,
            &make(r#"<m:phantPr><m:show m:val="0"/></m:phantPr>"#),
        );
        assert!(
            (visible.ascent - hidden.ascent).abs() < 0.05,
            "a hidden numerator keeps the fraction's ascent: visible {} hidden {}",
            visible.ascent,
            hidden.ascent
        );
        assert!(
            (visible.width - hidden.width).abs() < 0.05,
            "and its width: visible {} hidden {}",
            visible.width,
            hidden.width
        );
    }

    #[test]
    fn math_layout_a_phantom_that_shows_nothing_keeps_its_space() {
        // Word's PDF of the math phantom panel: "a +       + b" — a
        // phantom with m:show m:val="0" paints nothing and keeps the
        // width of its content.
        let font = stix();
        let body = "<m:e><m:r><m:t>xyz</m:t></m:r></m:e>";
        let visible = lay(&font, false, &format!("<m:phant>{body}</m:phant>"));
        let hidden = lay(
            &font,
            false,
            &format!(r#"<m:phant><m:phantPr><m:show m:val="0"/></m:phantPr>{body}</m:phant>"#),
        );
        assert!(
            visible.glyphs.iter().any(|g| g.text.contains(italic('x'))),
            "the visible phantom paints its content: {visible:?}"
        );
        assert!(
            hidden.glyphs.is_empty() && hidden.rules.is_empty(),
            "the hidden phantom paints something: {hidden:?}"
        );
        assert!(
            (hidden.width - visible.width).abs() < 0.05,
            "the hidden phantom loses its width: {hidden:?}"
        );
        assert!(
            (hidden.ascent - visible.ascent).abs() < 0.05,
            "the hidden phantom loses its ascent: {hidden:?}"
        );
        assert!(
            (hidden.descent - visible.descent).abs() < 0.05,
            "the hidden phantom loses its descent: {hidden:?}"
        );
    }

    #[test]
    fn math_layout_a_phantom_zeroes_the_dimensions_it_is_asked_to() {
        let font = stix();
        let body = "<m:e><m:r><m:t>xyz</m:t></m:r></m:e>";
        let b = lay(
            &font,
            false,
            &format!(
                r#"<m:phant><m:phantPr><m:zeroWid m:val="1"/><m:zeroAsc m:val="1"/><m:zeroDesc m:val="1"/></m:phantPr>{body}</m:phant>"#
            ),
        );
        assert_eq!(b.width, 0.0, "zeroWid keeps a width: {b:?}");
        assert_eq!(b.ascent, 0.0, "zeroAsc keeps an ascent: {b:?}");
        assert_eq!(b.descent, 0.0, "zeroDesc keeps a descent: {b:?}");
        // The content still shows: only the space is zeroed.
        assert!(
            b.glyphs.iter().any(|g| g.text.contains(italic('x'))),
            "the phantom's content is gone: {b:?}"
        );
    }

    #[test]
    fn math_layout_a_visible_phantom_zeroes_the_space_a_hidden_one_inside_keeps() {
        // #441 review (CodeRabbit): a visible phantom with m:zeroWid,
        // m:zeroAsc or m:zeroDesc around a hidden one zeroes the space the
        // hidden one keeps, as a hidden phantom with the same flags does:
        // the fraction around it does not grow back to the hidden content.
        let font = stix();
        let xyz = "<m:e><m:r><m:t>xyz</m:t></m:r></m:e>";
        let hide = r#"<m:show m:val="0"/>"#;
        let frac = |num: String| {
            lay(
                &font,
                true,
                &format!("<m:f><m:num>{num}</m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>"),
            )
        };
        for flag in ["zeroWid", "zeroAsc", "zeroDesc"] {
            let zero = format!(r#"<m:{flag} m:val="1"/>"#);
            let nested = frac(format!(
                "<m:phant><m:phantPr>{zero}</m:phantPr><m:e>\
                 <m:phant><m:phantPr>{hide}</m:phantPr>{xyz}</m:phant></m:e></m:phant>"
            ));
            let single = frac(format!(
                "<m:phant><m:phantPr>{zero}{hide}</m:phantPr>{xyz}</m:phant>"
            ));
            for (what, a, b) in [
                ("width", nested.width, single.width),
                ("ascent", nested.ascent, single.ascent),
                ("descent", nested.descent, single.descent),
            ] {
                assert!(
                    (a - b).abs() < 0.05,
                    "{flag}: the nested phantom keeps the {what} the single one zeroes: {a} vs {b}"
                );
            }
        }
    }

    #[test]
    fn math_layout_a_transparent_phantom_lays_out_as_the_visible_one() {
        let font = stix();
        let body = "<m:e><m:r><m:t>xyz</m:t></m:r></m:e>";
        let plain = lay(&font, false, &format!("<m:phant>{body}</m:phant>"));
        let transp = lay(
            &font,
            false,
            &format!(r#"<m:phant><m:phantPr><m:transp m:val="1"/></m:phantPr>{body}</m:phant>"#),
        );
        assert!(
            (transp.width - plain.width).abs() < 0.05,
            "m:transp changes the width: {transp:?}"
        );
        assert_eq!(transp.glyphs.len(), plain.glyphs.len(), "{transp:?}");
    }

    #[test]
    fn math_layout_radical_rule_reaches_the_top_of_an_assembled_sign() {
        let font = stix();
        let mut body = BAR.to_string();
        for _ in 0..6 {
            body =
                format!("<m:f><m:num>{body}</m:num><m:den><m:r><m:t>b</m:t></m:r></m:den></m:f>");
        }
        let body_box = lay(&font, true, &body);
        let c = font.constants();
        let gap = font.scale(c.radical_display_vertical_gap, SIZE);
        let thickness = font.scale(c.radical_rule_thickness, SIZE);
        let sign = stretch_glyph(
            &font,
            '\u{221A}',
            body_box.ascent + body_box.descent + gap + thickness,
            SIZE,
            -body_box.descent,
            true,
        );
        assert!(sign.glyphs.len() > 1, "test must exercise a glyph assembly");
        let omml = format!(
            "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>{body}</m:e></m:rad>"
        );
        let laid = lay(&font, true, &omml);
        let rule = laid.rules.last().unwrap();
        assert!(
            rule.y_top + 0.05 >= sign.ascent,
            "radical rule {} ends below assembled sign {}",
            rule.y_top,
            sign.ascent
        );
    }
}
