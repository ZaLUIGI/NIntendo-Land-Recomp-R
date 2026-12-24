//! GX2 draws a rectangle from three corners. The fourth is made up here.

/// One vertex-rate stream, four words per vertex.
pub struct Stream<'a> {
    pub words: &'a [u32],
    pub integer: bool,
}

/// De-indexed streams with four vertices per rectangle, and the indices of
/// two triangles for each. `position` is the stream whose x and y tell which
/// corner lies opposite the diagonal.
pub fn expand(
    streams: &[Stream<'_>],
    position: Option<usize>,
    indices: &[u32],
) -> (Vec<Vec<u32>>, Vec<u32>) {
    let mut expanded: Vec<Vec<u32>> = streams.iter().map(|_| Vec::new()).collect();
    let mut triangles = Vec::with_capacity(indices.len() * 2);
    for (number, rect) in indices.as_chunks::<3>().0.iter().enumerate() {
        let corners = *rect;
        let pivot = position.map_or(0, |at| pivot_corner(streams[at].words, corners));
        // Rotating keeps the winding.
        let order = [
            corners[pivot],
            corners[(pivot + 1) % 3],
            corners[(pivot + 2) % 3],
        ];
        for (stream, out) in streams.iter().zip(&mut expanded) {
            let [p, a, b] = order.map(|index| vertex(stream.words, index));
            out.extend(p.into_iter().chain(a).chain(b));
            out.extend((0..4).map(|i| fourth(p[i], a[i], b[i], stream.integer)));
        }
        let first = number as u32 * 4;
        triangles.extend([first, first + 1, first + 2, first + 2, first + 1, first + 3]);
    }
    (expanded, triangles)
}

fn vertex(words: &[u32], index: u32) -> [u32; 4] {
    let at = index as usize * 4;
    words
        .get(at..at + 4)
        .map_or([0; 4], |slice| [slice[0], slice[1], slice[2], slice[3]])
}

/// The corner facing the longest edge.
fn pivot_corner(words: &[u32], corners: [u32; 3]) -> usize {
    let at = corners.map(|index| {
        let v = vertex(words, index);
        [f32::from_bits(v[0]), f32::from_bits(v[1])]
    });
    let length = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2);
    let opposite = [
        length(at[1], at[2]),
        length(at[2], at[0]),
        length(at[0], at[1]),
    ];
    (1..3).fold(0, |best, i| {
        if opposite[i] > opposite[best] {
            i
        } else {
            best
        }
    })
}

fn fourth(pivot: u32, a: u32, b: u32, integer: bool) -> u32 {
    if integer {
        a.wrapping_add(b).wrapping_sub(pivot)
    } else {
        (f32::from_bits(a) + f32::from_bits(b) - f32::from_bits(pivot)).to_bits()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(points: &[[f32; 2]]) -> Vec<u32> {
        points
            .iter()
            .flat_map(|p| [p[0].to_bits(), p[1].to_bits(), 0, 0])
            .collect()
    }

    fn point(words: &[u32], index: usize) -> [f32; 2] {
        [
            f32::from_bits(words[index * 4]),
            f32::from_bits(words[index * 4 + 1]),
        ]
    }

    #[test]
    fn completes_a_rectangle_whichever_corner_comes_first() {
        let corners = [[0.0, 0.0], [4.0, 0.0], [0.0, 2.0]];
        for order in [[0, 1, 2], [1, 2, 0], [2, 0, 1]] {
            let data = words(&corners);
            let stream = [Stream {
                words: &data,
                integer: false,
            }];
            let (out, triangles) = expand(&stream, Some(0), &order);
            assert_eq!(point(&out[0], 3), [4.0, 2.0]);
            assert_eq!(triangles, [0, 1, 2, 2, 1, 3]);
        }
    }

    #[test]
    fn integer_attributes_stay_integers() {
        let data = [1, 0, 0, 0, 5, 0, 0, 0, 1, 7, 0, 0];
        let stream = [Stream {
            words: &data,
            integer: true,
        }];
        let (out, _) = expand(&stream, None, &[0, 1, 2]);
        assert_eq!(out[0][12..14], [5, 7]);
    }
}
