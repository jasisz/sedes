//! The first of one, two or three bytes in a buffer.
//!
//! Most searches of a pattern space end within 64 bytes of where they
//! begin.  memchr gets there through a branch for its first 16 bytes, one
//! for its loop and one for which of its four registers holds the byte,
//! each taken or not as the bytes happen to fall: on `Nat.two_pow` about
//! one mispredicted branch a call, some 13 cycles.  So the first 64 bytes
//! are compared at once, into one mask with a bit a byte, and there is one
//! branch: is the byte there.  Past them, memchr.  Where the caller has the
//! whole buffer and fewer than 64 bytes are left, the last 64 of the buffer
//! are read instead (`at`); a buffer or a slice shorter than 64 bytes goes
//! to memchr.

/// The first place of a byte of `n` (`K` of them: 1 to 3) in `buf` at or
/// after `start` (< `buf.len()`), as an offset from `start`.
#[inline(always)]
pub fn at<const K: usize>(n: [u8; 3], buf: &[u8], start: usize) -> Option<usize> {
    let r = at0::<K>(n, buf, start);
    debug_assert_eq!(r, slow::<K>(n, &buf[start..]));
    r
}
#[inline(always)]
fn at0<const K: usize>(n: [u8; 3], buf: &[u8], start: usize) -> Option<usize> {
    #[cfg(target_arch = "aarch64")]
    if buf.len() >= 64 {
        let left = buf.len() - start;
        if left < 64 {
            // SAFETY: the last 64 bytes of `buf`
            let m = unsafe { mask64::<K>(buf.as_ptr().add(buf.len() - 64), n) } >> (64 - left);
            return if m != 0 { Some(m.trailing_zeros() as usize) } else { None };
        }
        return front::<K>(n, &buf[start..]);
    }
    slow::<K>(n, &buf[start..])
}

/// The first place of a byte of `n` (`K` of them) in `h`.
#[inline(always)]
pub fn first<const K: usize>(n: [u8; 3], h: &[u8]) -> Option<usize> {
    let r = first0::<K>(n, h);
    debug_assert_eq!(r, slow::<K>(n, h));
    r
}
#[inline(always)]
fn first0<const K: usize>(n: [u8; 3], h: &[u8]) -> Option<usize> {
    #[cfg(target_arch = "aarch64")]
    if h.len() >= 64 {
        return front::<K>(n, h);
    }
    slow::<K>(n, h)
}

#[cfg(target_arch = "aarch64")]
#[inline(always)]
fn front<const K: usize>(n: [u8; 3], h: &[u8]) -> Option<usize> {
    // SAFETY: h.len() >= 64
    let m = unsafe { mask64::<K>(h.as_ptr(), n) };
    if m != 0 {
        return Some(m.trailing_zeros() as usize);
    }
    if h.len() == 64 {
        return None;
    }
    slow::<K>(n, &h[64..]).map(|i| i + 64)
}

#[inline(always)]
fn slow<const K: usize>(n: [u8; 3], h: &[u8]) -> Option<usize> {
    match K {
        1 => memchr::memchr(n[0], h),
        2 => memchr::memchr2(n[0], n[1], h),
        _ => memchr::memchr3(n[0], n[1], n[2], h),
    }
}

/// a bit for every byte of the 64 at `p` that is one of `n` (`K` of them)
#[cfg(target_arch = "aarch64")]
#[inline(always)]
unsafe fn mask64<const K: usize>(p: *const u8, n: [u8; 3]) -> u64 {
    use std::arch::aarch64::*;
    const W: [u8; 16] = [1, 2, 4, 8, 16, 32, 64, 128, 1, 2, 4, 8, 16, 32, 64, 128];
    let w = vld1q_u8(W.as_ptr());
    let n0 = vdupq_n_u8(n[0]);
    let n1 = vdupq_n_u8(n[1]);
    let n2 = vdupq_n_u8(n[2]);
    let eq = |v: uint8x16_t| {
        let mut e = vceqq_u8(v, n0);
        if K >= 2 {
            e = vorrq_u8(e, vceqq_u8(v, n1));
        }
        if K >= 3 {
            e = vorrq_u8(e, vceqq_u8(v, n2));
        }
        vandq_u8(e, w)
    };
    let a0 = eq(vld1q_u8(p));
    let a1 = eq(vld1q_u8(p.add(16)));
    let a2 = eq(vld1q_u8(p.add(32)));
    let a3 = eq(vld1q_u8(p.add(48)));
    let s = vpaddq_u8(vpaddq_u8(a0, a1), vpaddq_u8(a2, a3));
    vgetq_lane_u64::<0>(vreinterpretq_u64_u8(vpaddq_u8(s, s)))
}

#[cfg(test)]
mod tests {
    #[test]
    fn as_memchr() {
        let mut x = 7u32;
        for len in 0..300usize {
            let mut buf = vec![0u8; len];
            for b in buf.iter_mut() {
                x = x.wrapping_mul(1103515245).wrapping_add(12345);
                *b = b"abcdefgh"[(x >> 16) as usize % 8];
            }
            for start in 0..len {
                for n in [[b'a', b'b', b'c'], [b'h', b'g', b'x'], [b'z', b'y', b'x']] {
                    let h = &buf[start..];
                    assert_eq!(super::at::<1>(n, &buf, start), memchr::memchr(n[0], h));
                    assert_eq!(super::at::<2>(n, &buf, start), memchr::memchr2(n[0], n[1], h));
                    assert_eq!(super::at::<3>(n, &buf, start), memchr::memchr3(n[0], n[1], n[2], h));
                    assert_eq!(super::first::<1>(n, h), memchr::memchr(n[0], h));
                    assert_eq!(super::first::<2>(n, h), memchr::memchr2(n[0], n[1], h));
                    assert_eq!(super::first::<3>(n, h), memchr::memchr3(n[0], n[1], n[2], h));
                }
            }
        }
    }
}
