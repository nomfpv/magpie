//! Distances between German postcodes. Coordinates: GeoNames, CC BY 4.0.

static PLZ: &[u8] = include_bytes!("../assets/plz.bin");
const ROW: usize = 12;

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

pub fn km(a: &str, b: &str) -> Option<u32> {
    let ((la, oa), (lb, ob)) = (find(a)?, find(b)?);
    let rad = |x: f32| f64::from(x).to_radians();
    let (dla, dlo) = (rad(lb - la) / 2.0, rad(ob - oa) / 2.0);
    let h = dla.sin().powi(2) + rad(la).cos() * rad(lb).cos() * dlo.sin().powi(2);
    Some((12_742.0 * h.sqrt().asin()).round() as u32)
}

#[cfg(test)]
mod tests {
    #[test]
    fn distances() {
        assert_eq!(super::km("10115", "10115"), Some(0));
        let far = super::km("10115", "80331").unwrap();
        assert!((490..520).contains(&far), "{far}");
        assert_eq!(super::km("10115", "abcde"), None);
    }
}
