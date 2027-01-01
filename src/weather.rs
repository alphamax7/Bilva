//! A tiny weather reading — enough for the widget: the temperature and the
//! description out of wttr.in's JSON (`?format=j1`), found by scanning for
//! the two keys, no JSON parser.

/// The widget line, e.g. "12°C clear".
#[derive(Debug, Clone, PartialEq)]
pub struct Weather {
    pub temp_c: f32,
    pub desc: String,
}

impl Weather {
    /// The one line the widget shows.
    pub fn line(&self) -> String {
        format!("{}°C {}", self.temp_c.round() as i32, self.desc)
    }
}

/// The first `"key": "value"` string after `from`.
fn find_string(text: &str, from: usize, key: &str) -> Option<(String, usize)> {
    let needle = format!("\"{key}\"");
    let i = text[from..].find(&needle)? + from + needle.len();
    let rest = &text[i..];
    let colon = rest.find(':')?;
    let after = rest[colon + 1..].trim_start();
    if let Some(stripped) = after.strip_prefix('"') {
        let end = stripped.find('"')?;
        return Some((stripped[..end].to_string(), i));
    }
    // a bare number
    let end = after
        .find(|c: char| !(c.is_ascii_digit() || c == '-' || c == '.' || c == '+'))
        .unwrap_or(after.len());
    if end == 0 {
        return None;
    }
    Some((after[..end].to_string(), i))
}

/// Read `temp_C` and the first `weatherDesc[0].value` out of wttr.in's JSON.
pub fn parse_wttr(json: &str) -> Option<Weather> {
    let (temp_s, _) = find_string(json, 0, "temp_C")?;
    let temp_c: f32 = temp_s.parse().ok()?;
    // weatherDesc comes after temp_C in current_condition
    let desc_at = json.find("\"weatherDesc\"").unwrap_or(0);
    let desc = find_string(json, desc_at, "value")
        .map(|(v, _)| v)
        .unwrap_or_default();
    Some(Weather { temp_c, desc })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"current_condition":[{"temp_C":"12","weatherDesc":[{"value":"Clear"}],"humidity":"70"}]}"#;

    #[test]
    fn the_temperature_and_description_are_read() {
        let w = parse_wttr(SAMPLE).expect("parses");
        assert_eq!(w.temp_c, 12.0);
        assert_eq!(w.desc, "Clear");
        assert_eq!(w.line(), "12°C Clear");
    }

    #[test]
    fn a_numeric_temperature_without_quotes_works_too() {
        let w = parse_wttr(r#"{"temp_C": 12.5, "weatherDesc": [{"value": "Fog"}]}"#).unwrap();
        assert_eq!(w.temp_c, 12.5);
        assert_eq!(w.desc, "Fog");
    }

    #[test]
    fn a_missing_key_is_none() {
        assert!(parse_wttr("{}").is_none());
        assert!(parse_wttr(r#"{"temp_C":"nope"}"#).is_none());
    }

    #[test]
    fn a_missing_description_still_gives_the_temperature() {
        let w = parse_wttr(r#"{"temp_C":"7"}"#).unwrap();
        assert_eq!(w.desc, "");
        assert_eq!(w.line(), "7°C ");
    }
}
