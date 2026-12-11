use crate::json::{Value, under, write_string};
use crate::{Refused, Why, pointer_token};

/// The canonical form of RFC 8785: the same value always gives the same bytes, and so the same fingerprint.
///
/// # Errors
///
/// `not_finite` for a number past the largest double, which RFC 8785 has no form for, and `duplicate_name`, with its
/// pointer, for a value built with a member name twice in one object, which no I-JSON reader takes.
pub fn canonical(value: &Value) -> Result<String, Refused> {
    let mut out = String::new();
    write(value, &mut out)?;
    Ok(out)
}

fn write(value: &Value, out: &mut String) -> Result<(), Refused> {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(text) => {
            let n: f64 = text
                .as_str()
                .parse()
                .map_err(|_| Refused::new(Why::NotJson, format!("'{text}' is not a number.")))?;
            out.push_str(&number(n)?);
        }
        Value::String(s) => write_string(s, out),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out).map_err(|e| under(e, &i.to_string()))?;
            }
            out.push(']');
        }
        Value::Object(members) => {
            let mut sorted: Vec<&(String, Value)> = members.iter().collect();
            sorted.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
            if let Some(pair) = sorted.windows(2).find(|pair| pair[0].0 == pair[1].0) {
                let name = &pair[0].0;
                return Err(Refused {
                    why: Why::DuplicateName,
                    message: format!("The member '{name}' appears more than once in its object."),
                    pointer: Some(format!("/{}", pointer_token(name))),
                });
            }
            out.push('{');
            for (i, (name, item)) in sorted.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(name, out);
                out.push(':');
                write(item, out).map_err(|e| under(e, &pointer_token(name)))?;
            }
            out.push('}');
        }
    }
    Ok(())
}

/// A number as RFC 8785, section 3.2.2.3, writes it: the shortest digits that read back as the same double, laid out
/// as ECMAScript's Number.prototype.toString does.
///
/// # Errors
///
/// `not_finite` for NaN and the infinities.
///
/// # Panics
///
/// Never: the `expect`s hold for every finite double, since Rust's `LowerExp` always writes digits and an exponent.
pub fn number(n: f64) -> Result<String, Refused> {
    if !n.is_finite() {
        return Err(Refused::new(
            Why::NotFinite,
            "RFC 8785 has no form for NaN or an infinity.",
        ));
    }
    if n == 0.0 {
        return Ok("0".to_string());
    }
    // `{:e}` finds how many digits are needed but breaks a tie upward; ECMAScript takes the digits closest to the
    // double, ties to even, which Rust's exact formatting at that precision gives.
    let shortest = format!("{:e}", n.abs());
    let count = shortest
        .split_once('e')
        .expect("LowerExp writes an exponent")
        .0
        .chars()
        .filter(char::is_ascii_digit)
        .count();
    let closest = format!("{:.*e}", count - 1, n.abs());
    // At a power of two the gap below is half the gap above, so the closest digits can fall outside the double.
    let closest = if closest.parse::<f64>() == Ok(n.abs()) {
        closest
    } else {
        shortest
    };
    let (mantissa, exponent) = closest.split_once('e').expect("LowerExp writes an exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let digits = digits.trim_end_matches('0').to_string();
    let point = exponent.parse::<i32>().expect("an integer exponent") + 1;
    let length = digits.len() as i32;

    let written = if length <= point && point <= 21 {
        format!("{digits}{}", "0".repeat((point - length) as usize))
    } else if 0 < point && point <= 21 {
        format!("{}.{}", &digits[..point as usize], &digits[point as usize..])
    } else if -6 < point && point <= 0 {
        format!("0.{}{digits}", "0".repeat((-point) as usize))
    } else {
        let sign = if point >= 1 { '+' } else { '-' };
        let head = if length == 1 {
            digits
        } else {
            format!("{}.{}", &digits[..1], &digits[1..])
        };
        format!("{head}e{sign}{}", (point - 1).abs())
    };

    Ok(if n < 0.0 { format!("-{written}") } else { written })
}
