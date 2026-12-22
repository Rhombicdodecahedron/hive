//! Where a compilation moves on to its next moment, seen in the streamer's camera: inside one
//! moment the face moves a little, at the switch the whole box becomes someone else's, often
//! through a short crossfade that no single frame-to-frame change gives away.

/// Frames per second looked at, and their size (grey, one byte a pixel).
pub const FPS: f64 = 10.0;
pub const WIDTH: usize = 32;
pub const HEIGHT: usize = 18;

/// Mean difference from the moment's own pictures past which the box shows something else: a
/// streamer moving stays well under it, another streamer's camera goes well past it.
const JUMP: f64 = 30.0;
/// The moment's own pictures: its first second, a few poses rather than one.
const OWN: usize = 10;
/// Frames in a row that must stay past it: a streamer leaning into the camera is not a switch.
const HELD: usize = 3;

fn apart(a: &[u8], b: &[u8]) -> f64 {
    let sum: u32 = a.iter().zip(b).map(|(x, y)| x.abs_diff(*y) as u32).sum();
    sum as f64 / a.len().max(1) as f64
}

/// The first frame of the switch away from the first frames' picture, fade included.
pub fn switch(frames: &[Vec<u8>]) -> Option<usize> {
    let own = &frames[..OWN.min(frames.len() / 4).max(1).min(frames.len())];
    let d: Vec<f64> = frames
        .iter()
        .map(|f| own.iter().map(|o| apart(o, f)).fold(f64::MAX, f64::min))
        .collect();
    let k = (0..d.len()).find(|&i| d[i..(i + HELD).min(d.len())].iter().all(|v| *v > JUMP))?;
    // back to where the fade began: the difference climbs all the way through it, from the last
    // frame of the old picture
    let mut j = k;
    while j > 1 && d[j - 1] + 2.0 < d[j] {
        j -= 1;
    }
    Some(j + 1)
}

/// Mean change between two pictures in a row that only a hard cut makes: a game's camera
/// turning fast stays under it.
const CUT: f64 = 38.0;

/// The first picture after a hard cut, in the whole frame.
pub fn cut(frames: &[Vec<u8>]) -> Option<usize> {
    frames
        .windows(2)
        .position(|p| apart(&p[0], &p[1]) > CUT)
        .map(|i| i + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(v: u8) -> Vec<u8> {
        vec![v; WIDTH * HEIGHT]
    }

    #[test]
    fn a_crossfade_to_another_camera_is_found_where_it_starts() {
        let mut frames: Vec<Vec<u8>> = [100, 104, 108, 106, 108].map(frame).to_vec();
        frames.extend([120, 135, 150, 160, 160, 160].map(frame));
        assert_eq!(switch(&frames), Some(5));
    }

    #[test]
    fn a_hard_cut_is_found_and_a_fast_turn_is_not() {
        assert_eq!(cut(&[60, 62, 130, 131].map(frame)), Some(2));
        assert_eq!(cut(&[60, 80, 100, 120].map(frame)), None);
    }

    #[test]
    fn a_streamer_moving_for_a_moment_is_not_a_switch() {
        let frames: Vec<Vec<u8>> = [100, 104, 140, 140, 104, 100, 102].map(frame).to_vec();
        assert_eq!(switch(&frames), None);
    }
}
