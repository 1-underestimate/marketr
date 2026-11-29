//! Where the notes sit in the graph view: a force-directed layout.
//!
//! Linked notes pull together, all notes push apart, and a weak pull to the
//! centre keeps unlinked notes and separate groups in view (the
//! Fruchterman-Reingold method with gravity). It starts from a fixed spiral
//! instead of random places, so the same notes always give the same picture.
//!
//! Every pair of notes is compared in every round, which is fine for the
//! few thousand notes a folder holds; it runs off the UI thread. Pure,
//! tested without a window.

/// Rounds of settling. More makes little difference past this.
pub const ROUNDS: usize = 120;

/// Above this many nodes the rounds are cut so the work stays bounded.
const FULL_ROUNDS_UP_TO: usize = 600;

/// Places `count` nodes with `edges` between them (indexes into the nodes;
/// self edges and ones past the end are ignored). Each place is in
/// `0.0..=1.0` on both axes, the whole graph scaled to fill that square with
/// its proportions kept.
pub fn layout(count: usize, edges: &[(usize, usize)]) -> Vec<(f32, f32)> {
    match count {
        0 => return Vec::new(),
        1 => return vec![(0.5, 0.5)],
        _ => {}
    }
    let edges: Vec<(usize, usize)> = edges
        .iter()
        .copied()
        .filter(|(a, b)| a != b && *a < count && *b < count)
        .collect();

    // A spiral with the golden angle spreads any number of points evenly.
    let golden = std::f32::consts::PI * (3. - 5f32.sqrt());
    let mut places: Vec<(f32, f32)> = (0..count)
        .map(|i| {
            let radius = ((i as f32 + 0.5) / count as f32).sqrt();
            let angle = i as f32 * golden;
            (radius * angle.cos(), radius * angle.sin())
        })
        .collect();

    // The distance two nodes like to keep, for a disc of area pi.
    let ideal = (std::f32::consts::PI / count as f32).sqrt();
    let rounds = if count <= FULL_ROUNDS_UP_TO {
        ROUNDS
    } else {
        // The pair comparisons grow with the square of the count.
        (ROUNDS * FULL_ROUNDS_UP_TO * FULL_ROUNDS_UP_TO / (count * count)).max(12)
    };
    let mut moves = vec![(0f32, 0f32); count];
    for round in 0..rounds {
        moves.iter_mut().for_each(|step| *step = (0., 0.));
        // Every pair pushes apart.
        for a in 0..count {
            for b in (a + 1)..count {
                let (dx, dy) = (places[a].0 - places[b].0, places[a].1 - places[b].1);
                let distance_squared = (dx * dx + dy * dy).max(1e-6);
                let push = ideal * ideal / distance_squared;
                moves[a].0 += dx * push;
                moves[a].1 += dy * push;
                moves[b].0 -= dx * push;
                moves[b].1 -= dy * push;
            }
        }
        // Linked nodes pull together.
        for &(a, b) in &edges {
            let (dx, dy) = (places[a].0 - places[b].0, places[a].1 - places[b].1);
            let distance = (dx * dx + dy * dy).sqrt().max(1e-3);
            let pull = distance / ideal;
            moves[a].0 -= dx * pull;
            moves[a].1 -= dy * pull;
            moves[b].0 += dx * pull;
            moves[b].1 += dy * pull;
        }
        // Everything is drawn a little to the centre.
        for (place, step) in places.iter().zip(moves.iter_mut()) {
            step.0 -= place.0 * 0.6;
            step.1 -= place.1 * 0.6;
        }
        // Steps shrink as the rounds go, so the picture settles.
        let limit = ideal * (1. - round as f32 / rounds as f32).max(0.02);
        for (place, step) in places.iter_mut().zip(&moves) {
            let length = (step.0 * step.0 + step.1 * step.1).sqrt();
            if length > 0. && length.is_finite() {
                let scale = length.min(limit) / length;
                place.0 += step.0 * scale;
                place.1 += step.1 * scale;
            }
        }
    }
    fit(&mut places);
    places
}

/// Scales the places into `0.0..=1.0`, centred, proportions kept.
fn fit(places: &mut [(f32, f32)]) {
    let bounds = |axis: fn(&(f32, f32)) -> f32| {
        let (low, high) = places
            .iter()
            .map(axis)
            .fold((f32::MAX, f32::MIN), |(low, high), v| (low.min(v), high.max(v)));
        (low, high)
    };
    let (left, right) = bounds(|p| p.0);
    let (top, bottom) = bounds(|p| p.1);
    let span = (right - left).max(bottom - top);
    if !(span > 0.) || !span.is_finite() {
        places.iter_mut().for_each(|place| *place = (0.5, 0.5));
        return;
    }
    let (pad_x, pad_y) = ((span - (right - left)) / 2., (span - (bottom - top)) / 2.);
    for place in places.iter_mut() {
        place.0 = ((place.0 - left + pad_x) / span).clamp(0., 1.);
        place.1 = ((place.1 - top + pad_y) / span).clamp(0., 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn distance(a: (f32, f32), b: (f32, f32)) -> f32 {
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }

    #[test]
    fn few_nodes_have_simple_places() {
        assert!(layout(0, &[]).is_empty());
        assert_eq!(layout(1, &[]), vec![(0.5, 0.5)]);
        let two = layout(2, &[(0, 1)]);
        assert!(distance(two[0], two[1]) > 0.5);
    }

    #[test]
    fn every_place_is_inside_the_square_and_the_same_every_time() {
        let edges: Vec<(usize, usize)> = (0..39).map(|i| (i, i + 1)).collect();
        let first = layout(40, &edges);
        assert_eq!(first.len(), 40);
        for place in &first {
            assert!(place.0.is_finite() && place.1.is_finite());
            assert!((0. ..=1.).contains(&place.0) && (0. ..=1.).contains(&place.1), "{place:?}");
        }
        assert_eq!(first, layout(40, &edges));
        // The graph fills the square on its longer side.
        let widest = first.iter().map(|p| p.0).fold(0f32, f32::max) - first.iter().map(|p| p.0).fold(1f32, f32::min);
        let tallest = first.iter().map(|p| p.1).fold(0f32, f32::max) - first.iter().map(|p| p.1).fold(1f32, f32::min);
        assert!((widest.max(tallest) - 1.).abs() < 1e-4);
    }

    #[test]
    fn linked_nodes_end_up_closer_than_unlinked_ones() {
        // Two groups of five, each fully linked, with no link between them.
        let mut edges = Vec::new();
        for group in [0, 5] {
            for a in 0..5 {
                for b in (a + 1)..5 {
                    edges.push((group + a, group + b));
                }
            }
        }
        let places = layout(10, &edges);
        let mean = |pairs: &[(usize, usize)]| {
            pairs.iter().map(|(a, b)| distance(places[*a], places[*b])).sum::<f32>() / pairs.len() as f32
        };
        let across: Vec<(usize, usize)> = (0..5).flat_map(|a| (5..10).map(move |b| (a, b))).collect();
        assert!(mean(&edges) * 2. < mean(&across), "{} vs {}", mean(&edges), mean(&across));
    }

    #[test]
    fn nodes_do_not_pile_up_and_unlinked_ones_stay_in_view() {
        // A star and ten notes with no links at all.
        let edges: Vec<(usize, usize)> = (1..10).map(|i| (0, i)).collect();
        let places = layout(20, &edges);
        for a in 0..places.len() {
            for b in (a + 1)..places.len() {
                assert!(distance(places[a], places[b]) > 0.01, "{a} and {b} overlap");
            }
        }
    }

    #[test]
    fn bad_edges_are_ignored() {
        let places = layout(3, &[(0, 0), (1, 9), (7, 2), (0, 1)]);
        assert_eq!(places.len(), 3);
        assert!(places.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
    }

    #[test]
    fn a_big_graph_is_laid_out_in_bounded_time() {
        let count = 1500;
        let edges: Vec<(usize, usize)> = (1..count).map(|i| (i / 3, i)).collect();
        let started = std::time::Instant::now();
        let places = layout(count, &edges);
        let took = started.elapsed();
        assert_eq!(places.len(), count);
        assert!(places.iter().all(|p| p.0.is_finite() && p.1.is_finite()));
        println!("layout of {count} nodes took {took:?}");
        // Unoptimized test builds are several times slower; only the
        // optimized build is held to the bound.
        if !cfg!(debug_assertions) {
            assert!(took.as_secs_f32() < 2., "{took:?}");
        }
    }
}
