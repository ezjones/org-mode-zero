//! Small pure helpers over the tokens: the minibuffer cascade delay and the burst's particles.

/// One burst square: direction in radians and travel distance in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Particle {
    pub angle: f32,
    pub dist: f32,
}

/// The delay in ms before row `row` of a cascade starts; rows past the cap share the last delay.
pub fn cascade_delay_ms(row: usize) -> u64 {
    use crate::motion::tokens::*;
    STAGGER_LEAD + STAGGER_STEP * row.min(STAGGER_MAX_ROWS - 1) as u64
}

/// `n` particles from `seed`; the same seed gives the same list. Distances are in 24..=64.
pub fn burst_particles(seed: u64, n: usize) -> Vec<Particle> {
    // splitmix64: small, deterministic, no clock and no dependency.
    let mut state = seed;
    let mut next = move || {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    };
    let step = std::f32::consts::TAU / n.max(1) as f32;
    (0..n)
        .map(|i| Particle { angle: step * (i as f32 + (next() - 0.5) * 0.6), dist: 24.0 + next() * 40.0 })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::tokens::*;

    #[test]
    fn cascade_delay_caps_at_twelve() {
        assert_eq!(cascade_delay_ms(0), STAGGER_LEAD);
        assert_eq!(cascade_delay_ms(1), STAGGER_LEAD + STAGGER_STEP);
        let last = STAGGER_LEAD + STAGGER_STEP * (STAGGER_MAX_ROWS as u64 - 1);
        assert_eq!(cascade_delay_ms(11), last);
        assert_eq!(cascade_delay_ms(12), last);
        assert_eq!(cascade_delay_ms(500), last);
    }

    #[test]
    fn burst_particles_deterministic_and_bounded() {
        let a = burst_particles(7, BURST_N);
        assert_eq!(a, burst_particles(7, BURST_N));
        assert_ne!(a, burst_particles(8, BURST_N));
        assert_eq!(a.len(), BURST_N);
        assert!(a.iter().all(|p| (24.0..=64.0).contains(&p.dist)));
    }
}
