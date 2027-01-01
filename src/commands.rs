//! Natural-language commands for Quick Search — the BubuOS idea ("volume 40",
//! "timer 10 minutes", "close Chrome"). Pure text parsing, no Windows.

/// A command typed into the search field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// `volume 40` (0..=100)
    Volume(u8),
    /// `brightness 70` (0..=100)
    Brightness(u8),
    /// `timer 10 minutes` (seconds)
    Timer(u32),
    /// `dark mode` / `light mode`
    Theme(bool),
    /// `mute`
    Mute,
    /// `close Chrome`
    Close(String),
}

fn number(t: &str) -> Option<u8> {
    t.parse::<u32>().ok().map(|v| v.min(100) as u8)
}

/// Parse one line of text into a command, if it is one.
pub fn parse(text: &str) -> Option<Command> {
    let t = text.trim().to_lowercase();
    let mut words = t.split_whitespace();
    let head = words.next()?;
    let rest: Vec<&str> = words.collect();
    match head {
        "volume" => match rest.first() {
            Some(v) => number(v).map(Command::Volume),
            None => None,
        },
        "brightness" => match rest.first() {
            Some(v) => number(v).map(Command::Brightness),
            None => None,
        },
        "mute" => Some(Command::Mute),
        "dark" if rest.first() == Some(&"mode") => Some(Command::Theme(true)),
        "light" if rest.first() == Some(&"mode") => Some(Command::Theme(false)),
        "timer" => {
            let n = rest.first()?.parse::<u32>().ok()?;
            let unit = rest.get(1).copied().unwrap_or("seconds");
            let secs = match unit {
                "second" | "seconds" | "sec" | "secs" | "s" => n,
                "minute" | "minutes" | "min" | "mins" | "m" => n * 60,
                "hour" | "hours" | "h" => n * 3600,
                _ => return None,
            };
            Some(Command::Timer(secs))
        }
        "close" => {
            let name = rest.join(" ");
            if name.is_empty() {
                None
            } else {
                Some(Command::Close(name))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_and_brightness_take_a_number() {
        assert_eq!(parse("volume 40"), Some(Command::Volume(40)));
        assert_eq!(parse("  Brightness 70 "), Some(Command::Brightness(70)));
        assert_eq!(parse("volume 120"), Some(Command::Volume(100)));
        assert_eq!(parse("volume"), None);
        assert_eq!(parse("volume loud"), None);
    }

    #[test]
    fn a_timer_takes_a_unit() {
        assert_eq!(parse("timer 10 minutes"), Some(Command::Timer(600)));
        assert_eq!(parse("timer 30"), Some(Command::Timer(30)));
        assert_eq!(parse("timer 2 hours"), Some(Command::Timer(7200)));
        assert_eq!(parse("timer soon"), None);
    }

    #[test]
    fn theme_and_mute() {
        assert_eq!(parse("dark mode"), Some(Command::Theme(true)));
        assert_eq!(parse("light mode"), Some(Command::Theme(false)));
        assert_eq!(parse("mute"), Some(Command::Mute));
        assert_eq!(parse("dark"), None);
    }

    #[test]
    fn close_takes_the_rest_of_the_line() {
        assert_eq!(parse("close Chrome"), Some(Command::Close("chrome".into())));
        assert_eq!(parse("close"), None);
    }

    #[test]
    fn a_plain_name_is_not_a_command() {
        assert_eq!(parse("notepad"), None);
        assert_eq!(parse("calc"), None);
        assert_eq!(parse(""), None);
    }
}
