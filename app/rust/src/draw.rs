//! Copying and blending of pixels. Programs draw BGRA, Android shows RGBA, both with colours
//! already multiplied by their opacity.

/// A rectangle in physical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Rect { x0: x, y0: y, x1: x + w, y1: y + h }
    }
    pub fn is_empty(&self) -> bool {
        self.x0 >= self.x1 || self.y0 >= self.y1
    }
    pub fn and(&self, o: Rect) -> Rect {
        Rect { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) }
    }
    /// The smallest rectangle around both.
    pub fn or(&self, o: Rect) -> Rect {
        if self.is_empty() {
            o
        } else if o.is_empty() {
            *self
        } else {
            Rect { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
        }
    }
    pub fn contains(&self, o: Rect) -> bool {
        self.x0 <= o.x0 && self.y0 <= o.y0 && self.x1 >= o.x1 && self.y1 >= o.y1
    }
    pub fn moved(&self, dx: i32, dy: i32) -> Rect {
        Rect { x0: self.x0 + dx, y0: self.y0 + dy, x1: self.x1 + dx, y1: self.y1 + dy }
    }
}

/// Where a frame is drawn: `stride` is counted in pixels.
pub struct Canvas<'a> {
    pub pixels: &'a mut [u32],
    pub width: i32,
    pub height: i32,
    pub stride: usize,
}

/// A program's picture in shared memory, which the program may change or cut short at any time:
/// it is only read through raw pointers, inside `len`.
pub struct Source {
    pub ptr: *const u8,
    pub len: usize,
    pub width: i32,
    pub height: i32,
    /// In bytes.
    pub stride: usize,
    pub opaque: bool,
}

#[inline(always)]
fn swap(p: u32) -> u32 {
    (p & 0xff00_ff00) | ((p >> 16) & 0xff) | ((p & 0xff) << 16)
}

#[inline(always)]
fn over(s: u32, d: u32) -> u32 {
    let k = 255 - (s >> 24);
    let rb = (d & 0x00ff_00ff) * k + 0x0080_0080;
    let ag = ((d >> 8) & 0x00ff_00ff) * k + 0x0080_0080;
    let rb = ((rb + ((rb >> 8) & 0x00ff_00ff)) >> 8) & 0x00ff_00ff;
    let ag = (ag + ((ag >> 8) & 0x00ff_00ff)) & 0xff00_ff00;
    s.wrapping_add(rb | ag)
}

impl Canvas<'_> {
    fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    pub fn fill(&mut self, area: Rect, colour: u32) {
        let r = area.and(self.bounds());
        if r.is_empty() {
            return;
        }
        for y in r.y0..r.y1 {
            let o = y as usize * self.stride;
            self.pixels[o + r.x0 as usize..o + r.x1 as usize].fill(colour);
        }
    }

    /// Draws `src` stretched over `dst`, but only inside `clip`.
    pub fn draw(&mut self, src: &Source, dst: Rect, clip: Rect) {
        let r = dst.and(clip).and(self.bounds());
        let (w, h) = (dst.x1 - dst.x0, dst.y1 - dst.y0);
        if r.is_empty() || src.width <= 0 || src.height <= 0 || w <= 0 || h <= 0 {
            return;
        }
        if src.stride < src.width as usize * 4 || src.stride * (src.height as usize - 1) + src.width as usize * 4 > src.len {
            return;
        }
        let same = w == src.width && h == src.height;
        let n = (r.x1 - r.x0) as usize;
        let mut line: Vec<u32> = if same { Vec::new() } else { vec![0; n] };
        for y in r.y0..r.y1 {
            let o = y as usize * self.stride + r.x0 as usize;
            let out = &mut self.pixels[o..o + n];
            if same {
                let (sx, sy) = ((r.x0 - dst.x0) as usize, (y - dst.y0) as usize);
                // Inside the buffer: checked above for the whole picture.
                let row = unsafe { src.ptr.add(sy * src.stride + sx * 4) } as *const u32;
                blend(out, |i| unsafe { row.add(i).read_unaligned() }, src.opaque);
            } else {
                stretch(src, dst, y, r.x0, &mut line);
                blend(out, |i| line[i], src.opaque);
            }
        }
    }
}

#[inline(always)]
fn blend(out: &mut [u32], src: impl Fn(usize) -> u32, opaque: bool) {
    if opaque {
        for (i, d) in out.iter_mut().enumerate() {
            *d = swap(src(i)) | 0xff00_0000;
        }
    } else {
        for (i, d) in out.iter_mut().enumerate() {
            let s = swap(src(i));
            *d = match s >> 24 {
                255 => s,
                0 if s == 0 => *d,
                _ => over(s, *d),
            };
        }
    }
}

/// One line of the stretched picture, smoothed between neighbouring pixels.
fn stretch(src: &Source, dst: Rect, y: i32, x0: i32, line: &mut [u32]) {
    let (w, h) = ((dst.x1 - dst.x0) as i64, (dst.y1 - dst.y0) as i64);
    let at = |x: i64, y: i64| -> u32 {
        let x = x.clamp(0, src.width as i64 - 1) as usize;
        let y = y.clamp(0, src.height as i64 - 1) as usize;
        unsafe { (src.ptr.add(y * src.stride + x * 4) as *const u32).read_unaligned() }
    };
    let mix = |a: u32, b: u32, t: u32| -> u32 {
        let rb = ((a & 0x00ff_00ff) * (256 - t) + (b & 0x00ff_00ff) * t) >> 8;
        let ag = ((a >> 8) & 0x00ff_00ff) * (256 - t) + ((b >> 8) & 0x00ff_00ff) * t;
        (rb & 0x00ff_00ff) | (ag & 0xff00_ff00)
    };
    // Centres of pixels, in 1/256.
    let fy = ((2 * (y - dst.y0) as i64 + 1) * src.height as i64 * 128) / h - 128;
    let (sy, ty) = (fy >> 8, (fy & 255) as u32);
    for (i, out) in line.iter_mut().enumerate() {
        let fx = ((2 * (x0 as i64 + i as i64 - dst.x0 as i64) + 1) * src.width as i64 * 128) / w - 128;
        let (sx, tx) = (fx >> 8, (fx & 255) as u32);
        *out = mix(mix(at(sx, sy), at(sx + 1, sy), tx), mix(at(sx, sy + 1), at(sx + 1, sy + 1), tx), ty);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(px: &[u32], w: i32, h: i32, opaque: bool) -> Source {
        Source { ptr: px.as_ptr() as *const u8, len: px.len() * 4, width: w, height: h, stride: w as usize * 4, opaque }
    }

    #[test]
    fn copies_blends_and_clips() {
        let mut p = vec![0xff00_0000u32; 16];
        let mut c = Canvas { pixels: &mut p, width: 4, height: 4, stride: 4 };
        let red = [0xffff_0000u32; 4]; // BGRA in memory
        c.draw(&source(&red, 2, 2, false), Rect::new(3, 3, 2, 2), Rect::new(0, 0, 4, 4));
        assert_eq!(p[15], 0xff00_00ff); // RGBA in memory
        assert_eq!(p[14], 0xff00_0000);
        let mut c = Canvas { pixels: &mut p, width: 4, height: 4, stride: 4 };
        c.fill(Rect::new(0, 0, 1, 1), 0xffff_ffff);
        c.draw(&source(&[0x8000_0000], 1, 1, false), Rect::new(0, 0, 1, 1), Rect::new(0, 0, 4, 4));
        assert_eq!(p[0], 0xff7f_7f7f);
        // A buffer that is shorter than it claims is left alone.
        let mut c = Canvas { pixels: &mut p, width: 4, height: 4, stride: 4 };
        c.draw(&Source { len: 8, ..source(&red, 2, 2, true) }, Rect::new(0, 0, 2, 2), Rect::new(0, 0, 4, 4));
        assert_eq!(p[0], 0xff7f_7f7f);
    }

    #[test]
    fn stretches_flat_colour_exactly() {
        let mut p = vec![0u32; 64];
        let mut c = Canvas { pixels: &mut p, width: 8, height: 8, stride: 8 };
        c.draw(&source(&[0xff12_3456; 4], 2, 2, true), Rect::new(0, 0, 8, 8), Rect::new(0, 0, 8, 8));
        assert!(p.iter().all(|&x| x == 0xff56_3412), "{:x?}", p);
    }
}
