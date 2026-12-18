//! Page ranges as people write them: "1-3,8,10-", 1-based, in the order given.

/// The 0-based pages `spec` names in a document of `count` pages.
pub fn parse(spec: &str, count: u32) -> Result<Vec<u32>, String> {
    let mut out = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let number = |s: &str| -> Result<u32, String> {
            let s = s.trim();
            if s.eq_ignore_ascii_case("last") || s.eq_ignore_ascii_case("end") {
                return Ok(count);
            }
            let n: u32 = s.parse().map_err(|_| format!("“{part}” is not a page or a range of pages"))?;
            if n == 0 || n > count {
                return Err(format!("page {n} is outside 1–{count}"));
            }
            Ok(n)
        };
        let (from, to) = match part.split_once('-') {
            Some((a, b)) => (
                if a.trim().is_empty() { 1 } else { number(a)? },
                if b.trim().is_empty() { count } else { number(b)? },
            ),
            None => {
                let n = number(part)?;
                (n, n)
            }
        };
        if from <= to {
            out.extend(from - 1..to);
        } else {
            out.extend((to - 1..from).rev());
        }
    }
    if out.is_empty() {
        return Err(format!("no pages in “{spec}”"));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn ranges() {
        assert_eq!(parse("1-3,8,10-", 12).unwrap(), [0, 1, 2, 7, 9, 10, 11]);
        assert_eq!(parse("3-1", 5).unwrap(), [2, 1, 0]);
        assert_eq!(parse("-2, last", 5).unwrap(), [0, 1, 4]);
        assert!(parse("0", 5).is_err());
        assert!(parse("6", 5).unwrap_err().contains("outside"));
        assert!(parse("a-b", 5).is_err());
        assert!(parse(" , ", 5).is_err());
    }
}
