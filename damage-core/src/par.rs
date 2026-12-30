//! Rows shared out over plain threads.

/// Call `f(y, row)` for every row of `out`, on up to `threads` threads.
pub fn rows<T: Send>(out: &mut [T], width: usize, threads: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    if width == 0 || out.is_empty() {
        return;
    }
    let height = out.len() / width;
    let per = height.div_ceil(threads.clamp(1, height));
    let f = &f;
    let run = move |i: usize, chunk: &mut [T]| {
        for (j, row) in chunk.chunks_mut(width).enumerate() {
            f(i * per + j, row);
        }
    };
    if per >= height {
        return run(0, out);
    }
    std::thread::scope(|s| {
        for (i, chunk) in out.chunks_mut(per * width).enumerate() {
            s.spawn(move || run(i, chunk));
        }
    });
}
