//! The replay of a resolution from its dates, by the rules of core 6.5 in the text's order: the first test that holds
//! decides, and test 1, resolved, comes before every `because`.

use checkable_seal::Value;

/// A resolution's result and its case or `because`, as a replay gives them.
pub type Replayed = (&'static str, Option<&'static str>);

const NOT_FROM_DATES: &[&str] = &[
    "target_regulation_unknown",
    "target_not_in_register",
    "target_regulation_unread",
    "unit_ambiguous",
    "source_outside_units",
    "source_date_unknown",
    "renditions_unread",
];

const OPEN_END: &str = "9999-12-31";

/// Replays a resolution from D, C, P and S.
///
/// # Errors
///
/// When the resolution lacks a date the tests it reaches need: D or P for test 1, C outside the `because` values
/// that need no coverage, or S where P is not empty and does not hold D. A resolution that needs S and lacks it is
/// refused as `source_in_force_from_missing`.
pub fn replay(resolution: &Value) -> Result<Replayed, String> {
    let date = |name: &str| resolution.get(name).and_then(Value::as_str);
    let d = date("as_of").ok_or("the resolution has no as_of")?;
    let printed = windows(resolution)?;
    if holds(&printed, d) {
        return Ok(("resolved", None));
    }
    if let Some(because) = resolution.get("because").and_then(Value::as_str) {
        let decides = !matches!(because, "source_outside_units" | "source_date_unknown") || !printed.is_empty();
        if let Some(&because) = NOT_FROM_DATES.iter().find(|&&b| b == because).filter(|_| decides) {
            return Ok(("undetermined", Some(because)));
        }
    }
    let c = resolution
        .at(&["coverage", "from"])
        .and_then(Value::as_str)
        .ok_or("the resolution has no coverage")?;
    let s = date("source_in_force_from");

    if !printed.is_empty() && s.is_some_and(|s| s < c) {
        return Ok(("undetermined", Some("source_before_coverage")));
    }
    if !printed.is_empty() && d < c {
        return Ok(("undetermined", Some("date_before_coverage")));
    }
    if printed.is_empty() {
        return Ok(if resolution.has("target_marker_rendition") {
            ("resolved_at_other_date", Some("ended_before_coverage"))
        } else {
            ("dangling", None)
        });
    }
    let s = s.ok_or(
        "source_in_force_from_missing: P is not empty and does not hold D, and the resolution has no \
         source_in_force_from (S)",
    )?;
    if holds(&printed, s) {
        return Ok(("resolved_at_other_date", Some("ended_after_source")));
    }
    if printed.iter().all(|(_, until)| *until < s) {
        let case = if ended_on(resolution).as_deref() == Some(s) {
            "ended_on_source_date"
        } else {
            "ended_before_source"
        };
        return Ok(("resolved_at_other_date", Some(case)));
    }
    Ok(("resolved_at_other_date", Some("printed_after_source")))
}

/// The day after the last day of the last window in P: the `target_ended_on` of core 6.5.
///
/// `None` when P is empty, a window has no end, or the last end is not a calendar date.
pub(crate) fn ended_on(resolution: &Value) -> Option<String> {
    let printed = resolution.get("printed")?.as_array()?;
    let last = printed
        .iter()
        .map(|w| w.get("until").and_then(Value::as_str))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()?;
    day_after(last)
}

fn day_after(day: &str) -> Option<String> {
    let bytes = day.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                *b == b'-'
            } else {
                b.is_ascii_digit()
            }
        });
    if !shaped {
        return None;
    }
    let number = |range: std::ops::Range<usize>| day[range].parse::<u32>().ok();
    let (y, m, d) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let last = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    let next = match (m, d) {
        (_, 0) => return None,
        (_, d) if d < last => (y, m, d + 1),
        (12, 31) => (y + 1, 1, 1),
        (m, d) if d == last => (y, m + 1, 1),
        _ => return None,
    };
    Some(format!("{:04}-{:02}-{:02}", next.0, next.1, next.2))
}

fn windows(resolution: &Value) -> Result<Vec<(&str, &str)>, String> {
    let printed = resolution
        .get("printed")
        .and_then(Value::as_array)
        .ok_or("the resolution has no printed days")?;
    printed
        .iter()
        .map(|w| {
            let from = w
                .get("from")
                .and_then(Value::as_str)
                .ok_or("a printed window has no from")?;
            Ok((from, w.get("until").and_then(Value::as_str).unwrap_or(OPEN_END)))
        })
        .collect()
}

fn holds(windows: &[(&str, &str)], day: &str) -> bool {
    windows.iter().any(|&(from, until)| from <= day && day <= until)
}

#[cfg(test)]
mod tests {
    use super::*;
    use checkable_seal::parse;

    fn resolution(text: &str) -> Value {
        parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn a_unit_printed_on_d_is_resolved_whatever_because_says() {
        let r = resolution(
            r#"{"as_of":"2026-12-10","coverage":{"from":"2002-01-01"},"printed":[{"from":"2002-01-01"}],
                "because":"renditions_unread"}"#,
        );
        assert_eq!(replay(&r), Ok(("resolved", None)));
    }

    #[test]
    fn a_because_that_needs_no_dates_decides_when_p_does_not_hold_d() {
        let r = resolution(r#"{"as_of":"2026-12-10","printed":[],"because":"target_regulation_unread"}"#);
        assert_eq!(replay(&r), Ok(("undetermined", Some("target_regulation_unread"))));
    }

    #[test]
    fn source_outside_units_decides_only_when_p_is_not_empty() {
        let empty = resolution(
            r#"{"as_of":"2026-12-10","coverage":{"from":"2002-01-01"},"printed":[],"because":"source_outside_units"}"#,
        );
        assert_eq!(replay(&empty), Ok(("dangling", None)));
        let ended = resolution(
            r#"{"as_of":"2026-12-10","coverage":{"from":"2002-01-01"},"because":"source_outside_units",
                "printed":[{"from":"2002-01-01","until":"2010-01-01"}]}"#,
        );
        assert_eq!(replay(&ended), Ok(("undetermined", Some("source_outside_units"))));
    }

    #[test]
    fn a_missing_source_date_is_an_error_where_the_dated_cases_need_it() {
        let r = resolution(
            r#"{"as_of":"2026-12-10","coverage":{"from":"2002-01-01"},"printed":[{"from":"2002-01-01","until":"2010-01-01"}]}"#,
        );
        assert!(replay(&r).unwrap_err().starts_with("source_in_force_from_missing:"));
    }

    #[test]
    fn the_source_day_is_a_boundary_between_three_cases() {
        let ending = |until: &str| {
            resolution(&format!(
                r#"{{"as_of":"2026-12-10","coverage":{{"from":"2002-01-01"}},"source_in_force_from":"2024-01-01",
                    "printed":[{{"from":"2017-03-01","until":"2019-05-01"}},{{"from":"2020-01-01","until":"{until}"}}]}}"#
            ))
        };
        let case = |until| replay(&ending(until)).unwrap().1;
        assert_eq!(case("2023-12-31"), Some("ended_on_source_date"));
        assert_eq!(case("2023-12-30"), Some("ended_before_source"));
        assert_eq!(case("2024-01-01"), Some("ended_after_source"));
    }

    #[test]
    fn the_target_ends_the_day_after_the_last_window() {
        let printed = |untils: &[&str]| {
            let windows: Vec<String> = untils
                .iter()
                .map(|u| format!(r#"{{"from":"2000-01-01","until":"{u}"}}"#))
                .collect();
            resolution(&format!(r#"{{"printed":[{}]}}"#, windows.join(",")))
        };
        assert_eq!(
            ended_on(&printed(&["2010-03-31", "2008-12-31"])),
            Some("2010-04-01".to_owned())
        );
        assert_eq!(ended_on(&printed(&["2023-12-31"])), Some("2024-01-01".to_owned()));
        assert_eq!(ended_on(&printed(&["2024-02-28"])), Some("2024-02-29".to_owned()));
        assert_eq!(ended_on(&printed(&["2023-02-28"])), Some("2023-03-01".to_owned()));
        assert_eq!(ended_on(&printed(&["2100-02-28"])), Some("2100-03-01".to_owned()));
        assert_eq!(ended_on(&printed(&["2000-02-29"])), Some("2000-03-01".to_owned()));
        assert_eq!(ended_on(&printed(&["2023-02-30"])), None);
        assert_eq!(ended_on(&printed(&["2023-+1-01"])), None);
        assert_eq!(ended_on(&printed(&["2023-1-011"])), None);
        assert_eq!(ended_on(&resolution(r#"{"printed":[{"from":"2000-01-01"}]}"#)), None);
        assert_eq!(ended_on(&printed(&[])), None);
    }

    #[test]
    fn printed_after_source_when_every_window_starts_after_s() {
        let r = resolution(
            r#"{"as_of":"2026-12-10","coverage":{"from":"2002-01-01"},"source_in_force_from":"2005-01-01",
                "printed":[{"from":"2010-01-01","until":"2012-01-01"}]}"#,
        );
        assert_eq!(replay(&r), Ok(("resolved_at_other_date", Some("printed_after_source"))));
    }
}
