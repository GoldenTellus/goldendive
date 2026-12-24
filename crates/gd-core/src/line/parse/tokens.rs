pub(super) fn two_nums(tokens: &[&str]) -> Option<(i64, i64)> {
    if tokens.len() < 2 {
        return None;
    }
    Some((tokens[0].parse().ok()?, tokens[1].parse().ok()?))
}

pub(super) fn four_nums(tokens: &[&str]) -> Option<[i64; 4]> {
    if tokens.len() < 4 {
        return None;
    }
    Some([
        tokens[0].parse().ok()?,
        tokens[1].parse().ok()?,
        tokens[2].parse().ok()?,
        tokens[3].parse().ok()?,
    ])
}

pub(super) fn parse_click_tail(tokens: &[&str], start: usize) -> (&'static str, u8) {
    let mut button = "left";
    let mut count = 1;
    for tok in tokens.get(start..).unwrap_or(&[]) {
        match *tok {
            "left" | "right" | "middle" => {
                button = match *tok {
                    "right" => "right",
                    "middle" => "middle",
                    _ => "left",
                }
            }
            "x2" | "2" => count = 2,
            "x3" | "3" => count = 3,
            other if other.starts_with('x') && other[1..].chars().all(|c| c.is_ascii_digit()) => {
                count = other[1..].parse().unwrap_or(1)
            }
            _ => {}
        }
    }
    (button, count)
}
