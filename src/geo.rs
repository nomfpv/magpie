//! Distances between German postcodes. Coordinates: GeoNames, CC BY 4.0.

static PLZ: &[u8] = include_bytes!("../assets/plz.bin");
/// Postcode, latitude, longitude, state.
const ROW: usize = 13;
/// What the site calls the states, in the order of the table.
const STATES: [u32; 16] = [7970, 5510, 3331, 7711, 1, 9409, 4279, 61, 2428, 928, 4938, 285, 3799, 2165, 408, 3548];

fn row(i: usize) -> (u32, f32, f32) {
    let b = &PLZ[i * ROW..][..ROW];
    let word = |n: usize| [b[n], b[n + 1], b[n + 2], b[n + 3]];
    (u32::from_le_bytes(word(0)), f32::from_le_bytes(word(4)), f32::from_le_bytes(word(8)))
}

/// Where a postcode lies; an unknown one (post boxes) takes its closest neighbour in the same region.
fn find(plz: &str) -> Option<(f32, f32)> {
    if plz.len() != 5 {
        return None;
    }
    let want: u32 = plz.parse().ok()?;
    let n = PLZ.len() / ROW;
    let (mut lo, mut hi) = (0, n);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if row(mid).0 < want { lo = mid + 1 } else { hi = mid }
    }
    let near = [lo.checked_sub(1), (lo < n).then_some(lo)].into_iter().flatten().map(row).min_by_key(|r| r.0.abs_diff(want))?;
    (near.0 / 1000 == want / 1000).then_some((near.1, near.2))
}

pub fn known(plz: &str) -> bool {
    find(plz).is_some()
}

/// The states within reach, those first that have the most places in it.
pub fn states(home: &str, reach: u32) -> Vec<u32> {
    let Some(from) = find(home) else { return vec![] };
    let mut n = [0u32; STATES.len()];
    for i in 0..PLZ.len() / ROW {
        let (_, la, lo) = row(i);
        n[usize::from(PLZ[i * ROW + ROW - 1])] += u32::from(apart(from, (la, lo)) <= reach);
    }
    let mut all: Vec<(u32, u32)> = n.into_iter().zip(STATES).filter(|x| x.0 > 0).collect();
    all.sort_by_key(|x| std::cmp::Reverse(x.0));
    all.into_iter().map(|x| x.1).collect()
}

pub fn km(a: &str, b: &str) -> Option<u32> {
    Some(apart(find(a)?, find(b)?))
}

fn apart((la, oa): (f32, f32), (lb, ob): (f32, f32)) -> u32 {
    let rad = |x: f32| f64::from(x).to_radians();
    let (dla, dlo) = (rad(lb - la) / 2.0, rad(ob - oa) / 2.0);
    let h = dla.sin().powi(2) + rad(la).cos() * rad(lb).cos() * dlo.sin().powi(2);
    (12_742.0 * h.sqrt().asin()).round() as u32
}

#[cfg(test)]
mod tests {
    #[test]
    fn distances() {
        assert_eq!(super::km("10115", "10115"), Some(0));
        let far = super::km("10115", "80331").unwrap();
        assert!((490..520).contains(&far), "{far}");
        assert_eq!(super::km("10115", "abcde"), None);
        // Berlin alone, then with Brandenburg around it
        assert_eq!(super::states("10115", 5), [3331]);
        assert_eq!(super::states("10115", 40), [3331, 7711]);
        assert_eq!(super::states("99084", 600).len(), 16);
        assert!(super::states("", 40).is_empty());
    }
}
