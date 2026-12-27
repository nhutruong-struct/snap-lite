//! What a pin of every system does with the wheel: how far a picture may be zoomed.

/// No pin gets smaller than the mouse can hold, in pixels.
const MIN_SIZE: i32 = 24;

/// The zoom that is taken when so much is asked for, for a picture of that size.
pub fn allowed_zoom(before: f32, wanted: f32, width: i32, height: i32) -> f32 {
    // Back to the exact size when passing it, or the text would stay a little blurred.
    let passes = (before < 1.0 && wanted > 1.0) || (before > 1.0 && wanted < 1.0) || (wanted - 1.0).abs() < 0.03;
    let smallest = (MIN_SIZE as f32 / width.min(height).max(1) as f32).min(1.0);
    if passes { 1.0 } else { wanted.clamp(smallest.max(0.1), 8.0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zooming_stops_at_the_exact_size_and_at_the_ends() {
        assert_eq!(allowed_zoom(0.95, 1.045, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.05, 0.95, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.0, 1.02, 400, 300), 1.0);
        assert_eq!(allowed_zoom(1.0, 1.1, 400, 300), 1.1);
        assert_eq!(allowed_zoom(7.9, 9.0, 400, 300), 8.0);
        assert_eq!(allowed_zoom(0.2, 0.01, 400, 300), 0.1);
        assert_eq!(allowed_zoom(0.5, 0.2, 400, 48), 0.5); // no smaller than the mouse can hold
        assert_eq!(allowed_zoom(1.0, 0.5, 10, 10), 1.0);
    }
}
