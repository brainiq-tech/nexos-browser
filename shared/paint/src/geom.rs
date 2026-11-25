//! Rectangles and damage. Coordinates are `i32` and every operation saturates,
//! so hostile sizes can't overflow.

use alloc::vec::Vec;

/// An axis-aligned rectangle; empty when `w <= 0` or `h <= 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub w: i32,
    /// Height.
    pub h: i32,
}

impl Rect {
    /// A rectangle.
    #[must_use]
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x, y, w, h }
    }

    /// True if it covers no pixels.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// One past the right edge.
    #[must_use]
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.w)
    }

    /// One past the bottom edge.
    #[must_use]
    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.h)
    }

    /// The overlap, if any.
    #[must_use]
    pub fn intersect(&self, o: &Rect) -> Option<Rect> {
        let x = self.x.max(o.x);
        let y = self.y.max(o.y);
        let r = Rect::new(
            x,
            y,
            self.right().min(o.right()).saturating_sub(x),
            self.bottom().min(o.bottom()).saturating_sub(y),
        );
        (!r.is_empty()).then_some(r)
    }

    /// The bounding box of both (an empty side is ignored).
    #[must_use]
    pub fn union(&self, o: &Rect) -> Rect {
        if self.is_empty() {
            return *o;
        }
        if o.is_empty() {
            return *self;
        }
        let x = self.x.min(o.x);
        let y = self.y.min(o.y);
        Rect::new(
            x,
            y,
            self.right().max(o.right()).saturating_sub(x),
            self.bottom().max(o.bottom()).saturating_sub(y),
        )
    }

    /// True if the point is inside.
    #[must_use]
    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }

    /// Moved by (dx, dy).
    #[must_use]
    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(
            self.x.saturating_add(dx),
            self.y.saturating_add(dy),
            self.w,
            self.h,
        )
    }

    /// Number of pixels (0 if empty).
    #[must_use]
    pub fn area(&self) -> u64 {
        if self.is_empty() {
            0
        } else {
            self.w as u64 * self.h as u64
        }
    }
}

/// A set of damaged rectangles. Overlapping rectangles are merged; past
/// [`Damage::MAX`] entries everything collapses into one bounding box.
#[derive(Debug, Clone, Default)]
pub struct Damage {
    rects: Vec<Rect>,
}

impl Damage {
    /// Rectangles kept before collapsing to a bounding box.
    pub const MAX: usize = 16;

    /// Adds `r` (clipped to nothing if empty).
    pub fn add(&mut self, r: Rect) {
        if r.is_empty() {
            return;
        }
        let mut r = r;
        // Merge with anything it overlaps, repeatedly (a merge can grow into others).
        while let Some(i) = self.rects.iter().position(|o| o.intersect(&r).is_some()) {
            r = r.union(&self.rects.swap_remove(i));
        }
        self.rects.push(r);
        if self.rects.len() > Self::MAX {
            let all = self.rects.iter().fold(Rect::default(), |a, b| a.union(b));
            self.rects.clear();
            self.rects.push(all);
        }
    }

    /// Takes the rectangles out, clipped to `bounds`.
    pub fn take(&mut self, bounds: &Rect) -> Vec<Rect> {
        self.rects
            .drain(..)
            .filter_map(|r| r.intersect(bounds))
            .collect()
    }

    /// True if nothing is damaged.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rects.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn intersect_union_contains() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.intersect(&b), Some(Rect::new(5, 5, 5, 5)));
        assert_eq!(a.union(&b), Rect::new(0, 0, 15, 15));
        assert_eq!(
            a.intersect(&Rect::new(10, 0, 5, 5)),
            None,
            "edges touch only"
        );
        assert!(a.contains(9, 9) && !a.contains(10, 9));
        assert_eq!(Rect::default().union(&b), b);
    }

    #[test]
    fn damage_merges_overlaps_and_collapses() {
        let mut d = Damage::default();
        d.add(Rect::new(0, 0, 10, 10));
        d.add(Rect::new(5, 5, 10, 10));
        d.add(Rect::new(100, 100, 1, 1));
        let mut r = d.take(&Rect::new(0, 0, 1000, 1000));
        r.sort_by_key(|r| r.x);
        assert_eq!(r, [Rect::new(0, 0, 15, 15), Rect::new(100, 100, 1, 1)]);
        for i in 0..40 {
            d.add(Rect::new(i * 20, 0, 5, 5));
        }
        assert!(d.take(&Rect::new(0, 0, 10_000, 10)).len() <= Damage::MAX);
        d.add(Rect::new(-50, -50, 60, 60));
        assert_eq!(
            d.take(&Rect::new(0, 0, 100, 100)),
            [Rect::new(0, 0, 10, 10)]
        );
    }

    proptest! {
        #[test]
        fn intersection_is_inside_both(ax in -1000i32..1000, ay in -1000i32..1000, aw in -10i32..500, ah in -10i32..500,
                                       bx in -1000i32..1000, by in -1000i32..1000, bw in -10i32..500, bh in -10i32..500) {
            let a = Rect::new(ax, ay, aw, ah);
            let b = Rect::new(bx, by, bw, bh);
            if let Some(i) = a.intersect(&b) {
                prop_assert!(!i.is_empty());
                prop_assert!(i.x >= a.x && i.right() <= a.right() && i.x >= b.x && i.right() <= b.right());
                prop_assert!(i.y >= a.y && i.bottom() <= a.bottom() && i.y >= b.y && i.bottom() <= b.bottom());
            }
            let u = a.union(&b);
            for r in [a, b] {
                if !r.is_empty() {
                    prop_assert!(u.x <= r.x && u.right() >= r.right() && u.y <= r.y && u.bottom() >= r.bottom());
                }
            }
        }

        #[test]
        fn extreme_values_never_panic(v in proptest::array::uniform8(any::<i32>())) {
            let a = Rect::new(v[0], v[1], v[2], v[3]);
            let b = Rect::new(v[4], v[5], v[6], v[7]);
            let _ = (a.intersect(&b), a.union(&b), a.area(), a.offset(v[0], v[1]), a.contains(v[4], v[5]));
            let mut d = Damage::default();
            d.add(a);
            d.add(b);
            let _ = d.take(&Rect::new(0, 0, 1920, 1080));
        }
    }
}
