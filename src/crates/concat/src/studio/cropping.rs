// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Jareer Abdullah and Concat contributors
//! Cropping on the stage. While it is on, the selected picture is drawn
//! whole and the crop is a box over it: its corners and edges are dragged
//! to cut, and a press inside it slides the cut across the picture. The
//! crop is the same four numbers the inspector's fields write, so the two
//! stay in step and each drag is one undo step, as a transform's is.

use super::*;

/// The least of the picture a crop leaves across each axis; `tidy_crop`
/// keeps the same.
const LEAST: f64 = 0.05;
/// The most one edge cuts: as far as the inspector's fields go, so the box
/// never sets an edge they cannot show.
const MOST: f64 = 0.9;

/// A grip of the crop box, numbered from 30, after the mask's. The corners
/// and edges are the source's own - the left edge is the one `crop.left`
/// cuts, wherever a flip has drawn it - and `Pan` is a press inside the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CropGrip {
    TopLeft,
    TopRight,
    BottomRight,
    BottomLeft,
    Top,
    Right,
    Bottom,
    Left,
    Pan,
}

impl CropGrip {
    pub const FIRST: i32 = 30;

    /// The grip the overlay's number names, if it is the crop's.
    pub fn of(number: i32) -> Option<CropGrip> {
        Some(match number - Self::FIRST {
            0 => CropGrip::TopLeft,
            1 => CropGrip::TopRight,
            2 => CropGrip::BottomRight,
            3 => CropGrip::BottomLeft,
            4 => CropGrip::Top,
            5 => CropGrip::Right,
            6 => CropGrip::Bottom,
            7 => CropGrip::Left,
            _ => return None,
        })
    }

    /// Which edges the grip moves: left, top, right, bottom.
    fn edges(self) -> [bool; 4] {
        match self {
            CropGrip::TopLeft => [true, true, false, false],
            CropGrip::TopRight => [false, true, true, false],
            CropGrip::BottomRight => [false, false, true, true],
            CropGrip::BottomLeft => [true, false, false, true],
            CropGrip::Top => [false, true, false, false],
            CropGrip::Right => [false, false, true, false],
            CropGrip::Bottom => [false, false, false, true],
            CropGrip::Left => [true, false, false, false],
            CropGrip::Pan => [false; 4],
        }
    }
}

/// A clip's crop as four numbers, nothing cut being four noughts.
pub fn edges_of(crop: Option<model::Crop>) -> model::Crop {
    crop.unwrap_or(model::Crop {
        left: 0.0,
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
    })
}

/// The crop `start` with `grip` dragged from `from` to `to`, both points
/// in fractions of the source. An edge follows the pointer by as much as
/// the pointer moved, so a press a hair off the line does not jump it;
/// it stops at the picture's own edge, short of the opposite one and at
/// `MOST`. A pan moves the box whole and stops it where either of the
/// edges it carries would.
pub fn dragged(
    grip: CropGrip,
    start: model::Crop,
    from: (f64, f64),
    to: (f64, f64),
) -> model::Crop {
    let (du, dv) = (to.0 - from.0, to.1 - from.1);
    let mut crop = start;
    if grip == CropGrip::Pan {
        // A shift that would push the leading edge past nothing or the
        // trailing one past `MOST`, either way, is held to the nearer limit.
        let slide = |delta: f64, lead: f64, trail: f64| {
            let (low, high) = ((-lead).max(trail - MOST), trail.min(MOST - lead));
            if low > high {
                0.0
            } else {
                delta.clamp(low, high)
            }
        };
        let du = slide(du, start.left, start.right);
        let dv = slide(dv, start.top, start.bottom);
        crop.left = start.left + du;
        crop.right = start.right - du;
        crop.top = start.top + dv;
        crop.bottom = start.bottom - dv;
        return crop;
    }
    // As far as `MOST`, and short of the opposite edge by `LEAST`.
    let reach = |other: f64| MOST.min(1.0 - other - LEAST).max(0.0);
    let [left, top, right, bottom] = grip.edges();
    if left {
        crop.left = (start.left + du).clamp(0.0, reach(start.right));
    }
    if right {
        crop.right = (start.right - du).clamp(0.0, reach(start.left));
    }
    if top {
        crop.top = (start.top + dv).clamp(0.0, reach(start.bottom));
    }
    if bottom {
        crop.bottom = (start.bottom - dv).clamp(0.0, reach(start.top));
    }
    crop
}

/// Each edge to the nearest hundredth: what a drag with shift held lands
/// on, as a scale drag lands on twentieths.
pub fn rounded(crop: model::Crop) -> model::Crop {
    let round = |edge: f64| (edge * 100.0).round() / 100.0;
    model::Crop {
        left: round(crop.left),
        top: round(crop.top),
        right: round(crop.right),
        bottom: round(crop.bottom),
    }
}

/// The whole picture placed in the frame: the footprint it has uncropped,
/// and its flips. Turns a point of the source into one of the frame and
/// back - the compositor's forward map, as the stage's grips use it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CropFrame {
    footprint: Footprint,
    /// The output frame, in pixels.
    frame: (f64, f64),
    flip_h: bool,
    flip_v: bool,
}

impl CropFrame {
    pub fn new(footprint: &Footprint, frame: (u32, u32), flip_h: bool, flip_v: bool) -> CropFrame {
        CropFrame {
            footprint: *footprint,
            frame: (f64::from(frame.0.max(1)), f64::from(frame.1.max(1))),
            flip_h,
            flip_v,
        }
    }

    /// A point of the source, in fractions of it, as a fraction of the frame.
    pub fn frame_of(&self, (u, v): (f64, f64)) -> (f64, f64) {
        let f = &self.footprint;
        let px = if self.flip_h { 1.0 - u } else { u };
        let py = if self.flip_v { 1.0 - v } else { v };
        let lx = (px - 0.5) * f.w * self.frame.0;
        let ly = (py - 0.5) * f.h * self.frame.1;
        let (sin, cos) = f.rotation.to_radians().sin_cos();
        (
            f.cx + (lx * cos - ly * sin) / self.frame.0,
            f.cy + (lx * sin + ly * cos) / self.frame.1,
        )
    }

    /// A point of the frame, in fractions of it, as a fraction of the
    /// source; outside 0..1 off the picture.
    pub fn source_of(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let f = &self.footprint;
        let dx = (x - f.cx) * self.frame.0;
        let dy = (y - f.cy) * self.frame.1;
        let (sin, cos) = f.rotation.to_radians().sin_cos();
        let px = (dx * cos + dy * sin) / (f.w * self.frame.0).max(1e-6) + 0.5;
        let py = (-dx * sin + dy * cos) / (f.h * self.frame.1).max(1e-6) + 0.5;
        (
            if self.flip_h { 1.0 - px } else { px },
            if self.flip_v { 1.0 - py } else { py },
        )
    }

    /// The crop box's corners in the frame, in `CropGrip` order from
    /// `TopLeft`.
    pub fn corners(&self, crop: model::Crop) -> [(f64, f64); 4] {
        let (l, t, r, b) = (crop.left, crop.top, 1.0 - crop.right, 1.0 - crop.bottom);
        [(l, t), (r, t), (r, b), (l, b)].map(|at| self.frame_of(at))
    }

    /// A frame point on the overlay's thousand-unit box.
    fn path_point((x, y): (f64, f64)) -> String {
        format!("{:.2} {:.2}", x * 1000.0, y * 1000.0)
    }

    fn polygon(points: &[(f64, f64)]) -> String {
        let mut out = String::new();
        for (index, point) in points.iter().enumerate() {
            let verb = if index == 0 { "M" } else { "L" };
            out.push_str(&format!("{verb} {} ", Self::path_point(*point)));
        }
        out.push('Z');
        out
    }

    /// The crop box's outline, as path commands.
    pub fn outline(&self, crop: model::Crop) -> String {
        Self::polygon(&self.corners(crop))
    }

    /// The part of the picture the crop cuts away: the picture's outline
    /// with the box's inside it, for an even-odd fill to shade.
    pub fn shade(&self, crop: model::Crop) -> String {
        let whole = edges_of(None);
        format!("{} {}", self.outline(whole), self.outline(crop))
    }

    /// The thirds across the box, the lines a framing is judged against.
    pub fn thirds(&self, crop: model::Crop) -> String {
        let (l, t, r, b) = (crop.left, crop.top, 1.0 - crop.right, 1.0 - crop.bottom);
        let mut out = String::new();
        for third in [1.0 / 3.0, 2.0 / 3.0] {
            let u = l + (r - l) * third;
            let v = t + (b - t) * third;
            for (from, to) in [((u, t), (u, b)), ((l, v), (r, v))] {
                out.push_str(&format!(
                    "M {} L {} ",
                    Self::path_point(self.frame_of(from)),
                    Self::path_point(self.frame_of(to))
                ));
            }
        }
        out
    }
}

impl Studio {
    /// The clip being cropped on the stage: the one crop mode was turned
    /// on for, while it is still the only one selected.
    pub(super) fn crop_target(&self) -> Option<&str> {
        let id = self.crop_mode.as_deref()?;
        (self.sole_selection().as_deref() == Some(id)).then_some(id)
    }

    /// Whether `clip` is the one being cropped on the stage, and so is
    /// placed and drawn whole.
    pub(super) fn is_cropping(&self, clip: &Item) -> bool {
        if self.crop_mode.is_none() {
            return false;
        }
        let Some(target) = self.crop_target() else {
            return false;
        };
        doc_view::id_of(self.doc(), clip).is_some_and(|id| id.to_string() == target)
    }

    /// Whether `clip` can be cropped on the stage: a video or a still whose
    /// size is known. A title or a shape is drawn, with no edges of a
    /// source to cut.
    pub(super) fn crops_on_stage(&self, clip: &Item) -> bool {
        matches!(self.kind(clip), Kind::Video | Kind::Image)
            && doc_view::media_of(self.doc(), clip).is_some_and(|media| media.size.is_some())
    }

    /// The whole picture of `clip`, placed as the stage draws it.
    pub(super) fn crop_frame(&self, clip: &Item) -> CropFrame {
        CropFrame::new(
            &self.footprint(clip),
            self.output_size(),
            clip.picture.flip_h,
            clip.picture.flip_v,
        )
    }

    /// Turns cropping on the stage on, for the one picture selected, or
    /// off. The monitor draws the picture whole while it is on.
    pub fn set_crop_mode(&mut self, on: bool) {
        self.flush_commit();
        let target = self
            .sole_selection()
            .filter(|id| self.clip(id).is_some_and(|clip| self.crops_on_stage(clip)));
        self.crop_mode = if on { target } else { None };
        self.request_preview();
    }

    /// Leaves cropping on the stage, when it was on: the selection has
    /// moved off the picture, the timeline plays, or the export sheet
    /// shows the frame as it will be written.
    pub fn end_crop(&mut self) {
        if self.crop_mode.take().is_some() {
            self.request_preview();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crop(left: f64, top: f64, right: f64, bottom: f64) -> model::Crop {
        model::Crop {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn the_grips_are_numbered_after_the_masks() {
        assert_eq!(CropGrip::of(30), Some(CropGrip::TopLeft));
        assert_eq!(CropGrip::of(37), Some(CropGrip::Left));
        assert_eq!(CropGrip::of(38), None);
        assert_eq!(CropGrip::of(25), None);
    }

    #[test]
    fn an_edge_follows_the_pointer_and_stops_short_of_the_other() {
        let start = crop(0.1, 0.0, 0.2, 0.0);
        let left = dragged(CropGrip::Left, start, (0.1, 0.5), (0.3, 0.5));
        assert!((left.left - 0.3).abs() < 1e-9);
        assert_eq!(left.right, 0.2);
        // Past the right edge, it stops a sliver short of it.
        let far = dragged(CropGrip::Left, start, (0.1, 0.5), (2.0, 0.5));
        assert!((far.left - (1.0 - 0.2 - LEAST)).abs() < 1e-9);
        // Out past the picture's own edge, nothing is cut.
        let out = dragged(CropGrip::Right, start, (0.8, 0.5), (1.5, 0.5));
        assert_eq!(out.right, 0.0);
    }

    #[test]
    fn a_corner_moves_its_two_edges() {
        let moved = dragged(
            CropGrip::BottomRight,
            crop(0.0, 0.0, 0.0, 0.0),
            (1.0, 1.0),
            (0.7, 0.6),
        );
        assert!((moved.right - 0.3).abs() < 1e-9);
        assert!((moved.bottom - 0.4).abs() < 1e-9);
        assert_eq!((moved.left, moved.top), (0.0, 0.0));
    }

    #[test]
    fn a_pan_keeps_the_box_and_stops_at_the_picture() {
        let start = crop(0.1, 0.2, 0.3, 0.0);
        let moved = dragged(CropGrip::Pan, start, (0.5, 0.5), (0.6, 0.4));
        assert!((moved.left - 0.2).abs() < 1e-9 && (moved.right - 0.2).abs() < 1e-9);
        assert!((moved.top - 0.1).abs() < 1e-9 && (moved.bottom - 0.1).abs() < 1e-9);
        let far = dragged(CropGrip::Pan, start, (0.5, 0.5), (-1.0, 0.5));
        assert_eq!((far.left, far.right), (0.0, 0.4));
    }

    #[test]
    fn no_edge_cuts_more_than_the_fields_can_show() {
        // An edge dragged across the whole picture stops at `MOST`.
        let left = dragged(
            CropGrip::Left,
            crop(0.0, 0.0, 0.0, 0.0),
            (0.0, 0.5),
            (1.0, 0.5),
        );
        assert!((left.left - MOST).abs() < 1e-9);
        // A thin box slid to the far side stops with its far edge at `MOST`.
        let thin = crop(0.0, 0.0, 0.93, 0.0);
        let slid = dragged(CropGrip::Pan, thin, (0.03, 0.5), (2.0, 0.5));
        assert!(slid.left <= MOST + 1e-9 && slid.right <= MOST + 1e-9);
        assert!((slid.left + slid.right - 0.93).abs() < 1e-9);
    }

    #[test]
    fn source_and_frame_points_go_there_and_back() {
        let footprint = Footprint {
            cx: 0.4,
            cy: 0.55,
            w: 0.5,
            h: 0.6,
            rotation: 30.0,
        };
        let frame = CropFrame::new(&footprint, (1920, 1080), true, false);
        for point in [(0.0, 0.0), (1.0, 0.25), (0.3, 0.9)] {
            let back = frame.source_of(frame.frame_of(point));
            assert!((back.0 - point.0).abs() < 1e-9 && (back.1 - point.1).abs() < 1e-9);
        }
        // Flipped across, the source's left edge is drawn on the right.
        let plain = CropFrame::new(
            &Footprint {
                rotation: 0.0,
                ..footprint
            },
            (1920, 1080),
            true,
            false,
        );
        assert!(plain.frame_of((0.0, 0.5)).0 > plain.frame_of((1.0, 0.5)).0);
    }
}
