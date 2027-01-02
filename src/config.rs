//! One config file (TOML) for the glass parameters, the wallpaper constants
//! and the widget list — `TODO.md` Phase 3.
//!
//! The crate has no dependencies, so this is a small TOML reader for the
//! subset Bilva's config uses: `[section]` headers, `key = value` where the
//! value is a number, a boolean, a quoted string or an array of strings, and
//! `#` comments. Unknown keys are ignored so an older build reads a newer
//! file.
//!
//! ```toml
//! [glass]
//! refraction_strength = 2.15
//! edge_thickness = 5.0
//! corner_radius = 16.0
//! tint = [0.9, 0.95, 1.0]
//!
//! [wallpaper]
//! cols = 240
//! rows = 90
//! period = 14.0
//!
//! [widgets]
//! list = ["clock", "calendar"]
//! ```

/// The glass parameters, the same names the HLSL uniform block uses
/// (`uD`, `uE`, `uF` in `glass.hlsl`).
#[derive(Debug, Clone, PartialEq)]
pub struct GlassParams {
    pub refraction_strength: f32,
    pub edge_thickness: f32,
    pub chromatic_aberration: f32,
    pub frosted_opacity: f32,
    pub grain_opacity: f32,
    pub corner_radius: f32,
    pub shadow_opacity: f32,
    pub shadow_softness: f32,
    pub tint: [f32; 3],
    pub opacity: f32,
    pub blur_radius: f32,
}

impl Default for GlassParams {
    fn default() -> Self {
        Self {
            refraction_strength: 2.15,
            edge_thickness: 5.0,
            chromatic_aberration: 0.02,
            frosted_opacity: 0.35,
            grain_opacity: 0.0,
            corner_radius: 16.0,
            shadow_opacity: 0.30,
            shadow_softness: 18.0,
            tint: [0.92, 0.96, 1.0],
            opacity: 1.0,
            blur_radius: 12.0,
        }
    }
}

/// The wallpaper constants — must agree with `bilva::geometry`.
#[derive(Debug, Clone, PartialEq)]
pub struct WallpaperConfig {
    pub cols: u32,
    pub rows: u32,
    pub period: f32,
}

impl Default for WallpaperConfig {
    fn default() -> Self {
        Self {
            cols: crate::geometry::COLS,
            rows: crate::geometry::ROWS,
            period: crate::geometry::PERIOD,
        }
    }
}

/// The shell's own settings: icon sizes, the taskbar and the soak timer.
#[derive(Debug, Clone, PartialEq)]
pub struct ShellConfig {
    /// The app icon's size inside a dock chip (a fraction of the chip).
    pub dock_icon_scale: f32,
    /// The menu bar app icon, in px.
    pub menu_icon_size: f32,
    /// Hide the Windows taskbar while the shell runs.
    pub hide_taskbar: bool,
    /// > 0: soak mode, toggle one surface every N ms.
    pub soak_ms: u32,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            dock_icon_scale: 0.72,
            menu_icon_size: 26.0,
            hide_taskbar: true,
            soak_ms: 0,
        }
    }
}

impl ShellConfig {
    pub fn validate(&self) -> Result<(), ConfigError> {
        let check = |name: &str, v: f32, lo: f32, hi: f32| -> Result<(), ConfigError> {
            if v.is_finite() && v >= lo && v <= hi {
                Ok(())
            } else {
                Err(ConfigError {
                    line: 0,
                    message: format!("{name} = {v} is outside {lo}..{hi}"),
                })
            }
        };
        check("dock_icon_scale", self.dock_icon_scale, 0.2, 1.0)?;
        check("menu_icon_size", self.menu_icon_size, 10.0, 48.0)?;
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Config {
    pub glass: GlassParams,
    pub wallpaper: WallpaperConfig,
    /// Widget names, in draw order.
    pub widgets: Vec<String>,
    /// The shell's own settings.
    pub shell: ShellConfig,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigError {
    pub line: usize,
    pub message: String,
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for ConfigError {}

fn err(line: usize, message: &str) -> ConfigError {
    ConfigError {
        line,
        message: message.to_string(),
    }
}

/// A value as the parser reads it.
#[derive(Debug, Clone, PartialEq)]
enum Value {
    Number(f32),
    Bool(bool),
    Text(String),
    Numbers(Vec<f32>),
    List(Vec<String>),
}

fn parse_value(raw: &str, line: usize) -> Result<Value, ConfigError> {
    let s = raw.trim();
    if s.starts_with('[') {
        let inner = s
            .strip_prefix('[')
            .and_then(|x| x.strip_suffix(']'))
            .ok_or_else(|| err(line, "unterminated array"))?;
        let parts: Vec<&str> = inner
            .split(',')
            .map(|x| x.trim())
            .filter(|x| !x.is_empty())
            .collect();
        // numbers first: a tint is a list of floats
        let mut numbers = Vec::new();
        let mut all_numbers = !parts.is_empty();
        for part in &parts {
            match part.parse::<f32>() {
                Ok(n) => numbers.push(n),
                Err(_) => {
                    all_numbers = false;
                    break;
                }
            }
        }
        if all_numbers {
            return Ok(Value::Numbers(numbers));
        }
        let mut out = Vec::new();
        for part in parts {
            let p = part
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .ok_or_else(|| err(line, "array entries must be quoted strings or numbers"))?;
            out.push(p.to_string());
        }
        return Ok(Value::List(out));
    }
    if s.starts_with('"') {
        let p = s
            .strip_prefix('"')
            .and_then(|x| x.strip_suffix('"'))
            .ok_or_else(|| err(line, "unterminated string"))?;
        return Ok(Value::Text(p.to_string()));
    }
    if s == "true" || s == "false" {
        return Ok(Value::Bool(s == "true"));
    }
    s.parse::<f32>()
        .map(Value::Number)
        .map_err(|_| err(line, &format!("not a number: {s}")))
}

/// Parse a config file. Sections: `[glass]`, `[wallpaper]`, `[widgets]`.
/// Write the config back out in the same `bilva.toml` format `parse` reads —
/// the PC Settings surface edits the file with this.
pub fn to_toml(config: &Config) -> String {
    let g = &config.glass;
    let w = &config.wallpaper;
    let widgets: Vec<String> = config.widgets.iter().map(|s| format!("\"{s}\"")).collect();
    format!(
        "[glass]\n\
refraction_strength = {}\n\
edge_thickness = {}\n\
chromatic_aberration = {}\n\
frosted_opacity = {}\n\
grain_opacity = {}\n\
corner_radius = {}\n\
shadow_opacity = {}\n\
shadow_softness = {}\n\
opacity = {}\n\
blur_radius = {}\n\
tint = [{}, {}, {}]\n\
\n\
[wallpaper]\n\
cols = {}\n\
rows = {}\n\
period = {}\n\
\n\
[widgets]\n\
list = [{}]\n",
        g.refraction_strength,
        g.edge_thickness,
        g.chromatic_aberration,
        g.frosted_opacity,
        g.grain_opacity,
        g.corner_radius,
        g.shadow_opacity,
        g.shadow_softness,
        g.opacity,
        g.blur_radius,
        g.tint[0],
        g.tint[1],
        g.tint[2],
        w.cols,
        w.rows,
        w.period,
        widgets.join(", "),
    )
}

pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let mut config = Config::default();
    let mut section = String::new();

    for (index, raw_line) in text.lines().enumerate() {
        let line = index + 1;
        // strip a comment that is not inside a string
        let mut stripped = String::new();
        let mut in_string = false;
        for ch in raw_line.chars() {
            if ch == '"' {
                in_string = !in_string;
            }
            if ch == '#' && !in_string {
                break;
            }
            stripped.push(ch);
        }
        let line_text = stripped.trim();
        if line_text.is_empty() {
            continue;
        }

        if let Some(rest) = line_text.strip_prefix('[') {
            let name = rest
                .strip_suffix(']')
                .ok_or_else(|| err(line, "unterminated section header"))?;
            section = name.trim().to_string();
            continue;
        }

        let (key, value) = line_text
            .split_once('=')
            .ok_or_else(|| err(line, "expected key = value"))?;
        let key = key.trim();
        let value = parse_value(value, line)?;

        match (section.as_str(), key) {
            ("glass", "refraction_strength") => {
                config.glass.refraction_strength = number(value, line)?
            }
            ("glass", "edge_thickness") => config.glass.edge_thickness = number(value, line)?,
            ("glass", "chromatic_aberration") => {
                config.glass.chromatic_aberration = number(value, line)?
            }
            ("glass", "frosted_opacity") => config.glass.frosted_opacity = number(value, line)?,
            ("glass", "grain_opacity") => config.glass.grain_opacity = number(value, line)?,
            ("glass", "corner_radius") => config.glass.corner_radius = number(value, line)?,
            ("glass", "shadow_opacity") => config.glass.shadow_opacity = number(value, line)?,
            ("glass", "shadow_softness") => config.glass.shadow_softness = number(value, line)?,
            ("glass", "opacity") => config.glass.opacity = number(value, line)?,
            ("glass", "blur_radius") => config.glass.blur_radius = number(value, line)?,
            ("glass", "tint") => config.glass.tint = colour(value, line)?,
            ("wallpaper", "cols") => config.wallpaper.cols = number(value, line)? as u32,
            ("wallpaper", "rows") => config.wallpaper.rows = number(value, line)? as u32,
            ("wallpaper", "period") => config.wallpaper.period = number(value, line)?,
            ("widgets", "list") => config.widgets = list(value, line)?,
            ("shell", "dock_icon_scale") => config.shell.dock_icon_scale = number(value, line)?,
            ("shell", "menu_icon_size") => config.shell.menu_icon_size = number(value, line)?,
            ("shell", "hide_taskbar") => config.shell.hide_taskbar = boolean(value, line)?,
            ("shell", "soak_ms") => config.shell.soak_ms = number(value, line)?.max(0.0) as u32,
            _ => {} // unknown keys are ignored
        }
    }

    config.glass.validate()?;
    config.shell.validate()?;
    Ok(config)
}

fn boolean(value: Value, line: usize) -> Result<bool, ConfigError> {
    match value {
        Value::Bool(b) => Ok(b),
        _ => Err(err(line, "expected true or false")),
    }
}

fn number(value: Value, line: usize) -> Result<f32, ConfigError> {
    match value {
        Value::Number(n) => Ok(n),
        _ => Err(err(line, "expected a number")),
    }
}

fn colour(value: Value, line: usize) -> Result<[f32; 3], ConfigError> {
    match value {
        Value::Numbers(items) if items.len() == 3 => Ok([items[0], items[1], items[2]]),
        _ => Err(err(line, "a tint needs three numbers")),
    }
}

fn list(value: Value, line: usize) -> Result<Vec<String>, ConfigError> {
    match value {
        Value::List(items) => Ok(items),
        _ => Err(err(line, "expected a list of strings")),
    }
}

impl GlassParams {
    /// The ranges the shader can take without looking wrong.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let check = |name: &str, v: f32, lo: f32, hi: f32| -> Result<(), ConfigError> {
            if v.is_finite() && v >= lo && v <= hi {
                Ok(())
            } else {
                Err(ConfigError {
                    line: 0,
                    message: format!("{name} = {v} is outside {lo}..{hi}"),
                })
            }
        };
        check("refraction_strength", self.refraction_strength, 0.0, 8.0)?;
        check("edge_thickness", self.edge_thickness, 0.5, 60.0)?;
        check("chromatic_aberration", self.chromatic_aberration, 0.0, 0.2)?;
        check("frosted_opacity", self.frosted_opacity, 0.0, 1.0)?;
        check("grain_opacity", self.grain_opacity, 0.0, 1.0)?;
        check("corner_radius", self.corner_radius, 0.0, 200.0)?;
        check("shadow_opacity", self.shadow_opacity, 0.0, 1.0)?;
        check("shadow_softness", self.shadow_softness, 0.5, 200.0)?;
        check("opacity", self.opacity, 0.0, 1.0)?;
        check("blur_radius", self.blur_radius, 0.0, 80.0)?;
        for c in self.tint {
            check("tint", c, 0.0, 1.0)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shell_section_sets_icon_sizes_taskbar_and_soak() {
        let c = super::parse(
            "[shell]\ndock_icon_scale = 0.8\nmenu_icon_size = 30\nhide_taskbar = false\nsoak_ms = 5000\n",
        )
        .expect("parse");
        assert!((c.shell.dock_icon_scale - 0.8).abs() < 1e-6);
        assert!((c.shell.menu_icon_size - 30.0).abs() < 1e-6);
        assert!(!c.shell.hide_taskbar);
        assert_eq!(c.shell.soak_ms, 5000);
        // defaults when the section is absent
        let d = super::parse("[glass]\ncorner_radius = 20\n").expect("parse");
        assert_eq!(d.shell, super::ShellConfig::default());
    }

    #[test]
    fn a_shell_value_out_of_range_is_an_error() {
        assert!(super::parse("[shell]\ndock_icon_scale = 3.0\n").is_err());
        assert!(super::parse("[shell]\nmenu_icon_size = 1\n").is_err());
        assert!(super::parse("[shell]\nhide_taskbar = 5\n").is_err());
    }

    use super::*;

    #[test]
    fn an_empty_file_is_the_defaults() {
        let config = parse("").unwrap();
        assert_eq!(config.glass, GlassParams::default());
        assert_eq!(config.wallpaper, WallpaperConfig::default());
        assert!(config.widgets.is_empty());
    }

    #[test]
    fn reads_the_glass_numbers() {
        let config = parse(
            r#"
            # the glass
            [glass]
            refraction_strength = 3.5
            edge_thickness = 8.0
            corner_radius = 24.0
            tint = [0.9, 0.95, 1.0]
            "#,
        )
        .unwrap();
        assert_eq!(config.glass.refraction_strength, 3.5);
        assert_eq!(config.glass.edge_thickness, 8.0);
        assert_eq!(config.glass.corner_radius, 24.0);
        assert_eq!(config.glass.tint, [0.9, 0.95, 1.0]);
        // untouched keys keep their defaults
        assert_eq!(config.glass.opacity, GlassParams::default().opacity);
    }

    #[test]
    fn reads_the_wallpaper_and_the_widgets() {
        let config = parse(
            r#"
            [wallpaper]
            cols = 240
            rows = 90
            period = 14.0

            [widgets]
            list = ["clock", "calendar", "weather"]
            "#,
        )
        .unwrap();
        assert_eq!(config.wallpaper.cols, 240);
        assert_eq!(config.wallpaper.rows, 90);
        assert_eq!(config.wallpaper.period, 14.0);
        assert_eq!(config.widgets, vec!["clock", "calendar", "weather"]);
    }

    #[test]
    fn a_comment_after_a_value_is_ignored() {
        let config = parse("[glass]\ncorner_radius = 12.0 # css px\n").unwrap();
        assert_eq!(config.glass.corner_radius, 12.0);
    }

    #[test]
    fn a_hash_inside_a_string_is_kept() {
        let config = parse("[widgets]\nlist = [\"a#b\"]\n").unwrap();
        assert_eq!(config.widgets, vec!["a#b"]);
    }

    #[test]
    fn unknown_keys_are_ignored() {
        let config = parse("[glass]\nnew_thing = 1.0\n[other]\nx = 2\n").unwrap();
        assert_eq!(config.glass, GlassParams::default());
    }

    #[test]
    fn a_bad_number_names_the_line() {
        let error = parse("[glass]\ncorner_radius = wide\n").unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("not a number"));
    }

    #[test]
    fn a_line_without_an_equals_sign_is_an_error() {
        let error = parse("[glass]\ncorner_radius 12\n").unwrap_err();
        assert_eq!(error.line, 2);
    }

    #[test]
    fn out_of_range_values_are_refused() {
        let error = parse("[glass]\nopacity = 4.0\n").unwrap_err();
        assert!(error.message.contains("opacity"));
    }

    #[test]
    fn a_tint_needs_three_numbers() {
        let error = parse("[glass]\ntint = [1.0, 0.5]\n").unwrap_err();
        assert!(error.message.contains("three numbers"));
    }

    #[test]
    fn the_config_round_trips_through_to_toml() {
        let mut c = Config::default();
        c.glass.refraction_strength = 3.5;
        c.glass.corner_radius = 28.0;
        c.glass.tint = [0.9, 0.95, 1.0];
        c.wallpaper.period = 12.0;
        c.widgets = vec!["clock".into(), "calendar".into()];
        let text = to_toml(&c);
        let back = parse(&text).expect("to_toml output must parse");
        assert_eq!(back, c);
    }
}
