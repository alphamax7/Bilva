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
    /// The theme file in `themes/<theme>.toml`; empty means none.
    pub theme: String,
}

impl Default for ShellConfig {
    fn default() -> Self {
        Self {
            dock_icon_scale: 0.72,
            menu_icon_size: 26.0,
            hide_taskbar: true,
            soak_ms: 0,
            theme: String::new(),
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
    let w = &config.wallpaper;
    let sh = &config.shell;
    let widgets: Vec<String> = config.widgets.iter().map(|s| format!("\"{s}\"")).collect();
    format!(
        "[glass]\n{}\n[wallpaper]\ncols = {}\nrows = {}\nperiod = {}\n\n[widgets]\nlist = [{}]\n\n\
[shell]\ndock_icon_scale = {}\nmenu_icon_size = {}\nhide_taskbar = {}\nsoak_ms = {}\ntheme = \"{}\"\n",
        glass_body(&config.glass),
        w.cols,
        w.rows,
        w.period,
        widgets.join(", "),
        sh.dock_icon_scale,
        sh.menu_icon_size,
        sh.hide_taskbar,
        sh.soak_ms,
        sh.theme,
    )
}

/// How many blank lines sit at the end of `lines` — a new key goes before them.
fn trailing_blanks(lines: &[String]) -> usize {
    lines.iter().rev().take_while(|l| l.trim().is_empty()).count()
}

/// The `# comment` at the end of a line, or an empty string.
fn comment_of(raw: &str) -> String {
    let mut in_string = false;
    for (i, ch) in raw.char_indices() {
        if ch == '"' {
            in_string = !in_string;
        }
        if ch == '#' && !in_string {
            return raw[i..].to_string();
        }
    }
    String::new()
}

/// Rewrite the glass values in an existing `bilva.toml` text and leave every
/// other line alone: comments, unknown keys and sections this build does not
/// know survive a save from PC Settings. A missing `[glass]` section is added
/// at the end.
pub fn set_glass(text: &str, glass: &GlassParams) -> String {
    let values: [(&str, String); 11] = [
        ("refraction_strength", glass.refraction_strength.to_string()),
        ("edge_thickness", glass.edge_thickness.to_string()),
        ("chromatic_aberration", glass.chromatic_aberration.to_string()),
        ("frosted_opacity", glass.frosted_opacity.to_string()),
        ("grain_opacity", glass.grain_opacity.to_string()),
        ("corner_radius", glass.corner_radius.to_string()),
        ("shadow_opacity", glass.shadow_opacity.to_string()),
        ("shadow_softness", glass.shadow_softness.to_string()),
        ("opacity", glass.opacity.to_string()),
        ("blur_radius", glass.blur_radius.to_string()),
        (
            "tint",
            format!("[{}, {}, {}]", glass.tint[0], glass.tint[1], glass.tint[2]),
        ),
    ];

    let mut out: Vec<String> = Vec::new();
    let mut in_glass = false;
    let mut seen = [false; 11];
    let mut glass_end: Option<usize> = None;

    for raw in text.lines() {
        let stripped = strip_comment(raw);
        let trimmed = stripped.trim();
        if let Some(rest) = trimmed.strip_prefix('[') {
            if let Some(name) = rest.strip_suffix(']') {
                if in_glass {
                    glass_end = Some(out.len() - trailing_blanks(&out));
                }
                in_glass = name.trim() == "glass";
            }
            out.push(raw.to_string());
            continue;
        }
        if in_glass {
            if let Some((key, _)) = trimmed.split_once('=') {
                let key = key.trim();
                if let Some(slot) = values.iter().position(|(k, _)| *k == key) {
                    seen[slot] = true;
                    let comment = comment_of(raw);
                    let mut line = format!("{key} = {}", values[slot].1);
                    if !comment.is_empty() {
                        line.push_str("  ");
                        line.push_str(&comment);
                    }
                    out.push(line);
                    continue;
                }
            }
        }
        out.push(raw.to_string());
    }
    if in_glass {
        glass_end = Some(out.len() - trailing_blanks(&out));
    }

    let missing: Vec<String> = values
        .iter()
        .enumerate()
        .filter(|(i, _)| !seen[*i])
        .map(|(_, (key, value))| format!("{key} = {value}"))
        .collect();

    match glass_end {
        Some(end) => {
            for (n, line) in missing.iter().enumerate() {
                out.insert(end + n, line.clone());
            }
        }
        None => {
            if let Some(last) = out.last() {
                if !last.trim().is_empty() {
                    out.push(String::new());
                }
            }
            out.push("[glass]".to_string());
            for (key, value) in values.iter() {
                out.push(format!("{key} = {value}"));
            }
        }
    }

    let mut text = out.join("\n");
    text.push('\n');
    text
}

pub fn parse(text: &str) -> Result<Config, ConfigError> {
    let mut config = Config::default();
    let mut section = String::new();

    for (index, raw_line) in text.lines().enumerate() {
        let line = index + 1;
        let stripped = strip_comment(raw_line);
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
            ("shell", "theme") => config.shell.theme = text_value(value, line)?,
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

// ---------------------------------------------------------------- themes

/// The six surface roles a theme can restyle: the shapes the shell draws.
pub const THEME_ROLES: [&str; 6] = ["panel", "row", "pill", "tile", "menubar", "flyout"];

/// The theme schema this build reads.
pub const THEME_SCHEMA: u32 = 1;

/// Which edge the dock sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockEdge {
    Bottom,
    Top,
    Left,
    Right,
}

impl DockEdge {
    pub fn as_str(&self) -> &'static str {
        match self {
            DockEdge::Bottom => "bottom",
            DockEdge::Top => "top",
            DockEdge::Left => "left",
            DockEdge::Right => "right",
        }
    }

    fn from_name(name: &str) -> Option<DockEdge> {
        match name {
            "bottom" => Some(DockEdge::Bottom),
            "top" => Some(DockEdge::Top),
            "left" => Some(DockEdge::Left),
            "right" => Some(DockEdge::Right),
            _ => None,
        }
    }
}

/// How tightly the rows are stacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Density {
    Comfortable,
    Compact,
}

impl Density {
    pub fn as_str(&self) -> &'static str {
        match self {
            Density::Comfortable => "comfortable",
            Density::Compact => "compact",
        }
    }

    /// The pitch of one list row, in px — `card_rows` reads this.
    pub fn row_height(&self) -> f32 {
        match self {
            Density::Comfortable => 44.0,
            Density::Compact => 36.0,
        }
    }

    fn from_name(name: &str) -> Option<Density> {
        match name {
            "comfortable" => Some(Density::Comfortable),
            "compact" => Some(Density::Compact),
            _ => None,
        }
    }
}

/// The layout half of a theme: where the dock sits, which widgets draw and
/// in what order, and how tall a row is.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutConfig {
    pub dock: DockEdge,
    pub widgets: Vec<String>,
    pub density: Density,
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            dock: DockEdge::Bottom,
            widgets: Vec::new(),
            density: Density::Comfortable,
        }
    }
}

/// A theme file — `themes/<name>.toml`, read with the same parser as
/// `bilva.toml`: flat keys, `#` comments, unknown keys ignored.
///
/// ```toml
/// schema = 1
/// name = "Midnight"
///
/// [tokens]
/// radius.card = 12
/// motion.normal_ms = 250
///
/// [glass]
/// frosted_opacity = 0.62
/// tint = [0.08, 0.09, 0.11]
///
/// [glass.panel]
/// blur_radius = 22
/// corner_radius = 20
///
/// [layout]
/// dock = "bottom"
/// widgets = ["clock", "calendar", "weather"]
/// density = "comfortable"
/// ```
///
/// A `[glass.<role>]` starts from the theme's `[glass]`, so a role names only
/// what it changes. A role outside `THEME_ROLES` is ignored, like an unknown
/// key.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub schema: u32,
    pub name: String,
    /// The theme's base glass; every role starts from it.
    pub glass: GlassParams,
    /// The resolved style of each role the file named, in file order.
    pub surfaces: Vec<(String, GlassParams)>,
    pub tokens: crate::tokens::Tokens,
    pub layout: LayoutConfig,
}

impl Default for Theme {
    fn default() -> Self {
        Self {
            schema: THEME_SCHEMA,
            name: String::from("default"),
            glass: GlassParams::default(),
            surfaces: Vec::new(),
            tokens: crate::tokens::Tokens::default(),
            layout: LayoutConfig::default(),
        }
    }
}

impl Theme {
    /// The style a role draws with: its own `[glass.<role>]` if the theme
    /// names one, else the theme's `[glass]`.
    pub fn surface(&self, role: &str) -> &GlassParams {
        match self.surfaces.iter().find(|(name, _)| name == role) {
            Some((_, glass)) => glass,
            None => &self.glass,
        }
    }
}

/// Strip a `#` comment that is not inside a quoted string.
fn strip_comment(raw: &str) -> String {
    let mut out = String::new();
    let mut in_string = false;
    for ch in raw.chars() {
        if ch == '"' {
            in_string = !in_string;
        }
        if ch == '#' && !in_string {
            break;
        }
        out.push(ch);
    }
    out
}

fn text_value(value: Value, line: usize) -> Result<String, ConfigError> {
    match value {
        Value::Text(s) => Ok(s),
        _ => Err(err(line, "expected a quoted string")),
    }
}

/// Set one `[glass]` key; `false` when the key is not a glass key.
fn apply_glass(
    g: &mut GlassParams,
    key: &str,
    value: Value,
    line: usize,
) -> Result<bool, ConfigError> {
    match key {
        "refraction_strength" => g.refraction_strength = number(value, line)?,
        "edge_thickness" => g.edge_thickness = number(value, line)?,
        "chromatic_aberration" => g.chromatic_aberration = number(value, line)?,
        "frosted_opacity" => g.frosted_opacity = number(value, line)?,
        "grain_opacity" => g.grain_opacity = number(value, line)?,
        "corner_radius" => g.corner_radius = number(value, line)?,
        "shadow_opacity" => g.shadow_opacity = number(value, line)?,
        "shadow_softness" => g.shadow_softness = number(value, line)?,
        "opacity" => g.opacity = number(value, line)?,
        "blur_radius" => g.blur_radius = number(value, line)?,
        "tint" => g.tint = colour(value, line)?,
        _ => return Ok(false),
    }
    Ok(true)
}

/// Read a theme file. The `[glass.<role>]` sections resolve against the
/// theme's own `[glass]`, so the lines are collected first and applied after.
pub fn parse_theme(text: &str) -> Result<Theme, ConfigError> {
    // every `section / key / value` with the line it came from
    let mut lines: Vec<(String, String, Value, usize)> = Vec::new();
    let mut section = String::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line = index + 1;
        let stripped = strip_comment(raw_line);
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
        lines.push((
            section.clone(),
            key.trim().to_string(),
            parse_value(value, line)?,
            line,
        ));
    }

    let mut theme = Theme::default();

    // top-level keys, before any section header
    for (sec, key, value, line) in &lines {
        if !sec.is_empty() {
            continue;
        }
        match key.as_str() {
            "schema" => {
                let n = number(value.clone(), *line)?;
                if n.fract() != 0.0 || n < 0.0 {
                    return Err(err(*line, "schema must be a whole number"));
                }
                if n as u32 != THEME_SCHEMA {
                    return Err(err(
                        *line,
                        &format!("theme schema {} is not {THEME_SCHEMA}", n as u32),
                    ));
                }
                theme.schema = n as u32;
            }
            "name" => theme.name = text_value(value.clone(), *line)?,
            _ => {}
        }
    }

    // the base glass, then one resolved style per role
    for (sec, key, value, line) in &lines {
        if sec == "glass" {
            apply_glass(&mut theme.glass, key, value.clone(), *line)?;
        }
    }
    theme.glass.validate()?;

    let mut surfaces: Vec<(String, GlassParams)> = Vec::new();
    for (sec, key, value, line) in &lines {
        let role = match sec.strip_prefix("glass.") {
            Some(role) => role,
            None => continue,
        };
        if !THEME_ROLES.contains(&role) {
            continue; // an unknown role, like an unknown key
        }
        let index = match surfaces.iter().position(|(name, _)| name == role) {
            Some(i) => i,
            None => {
                surfaces.push((role.to_string(), theme.glass.clone()));
                surfaces.len() - 1
            }
        };
        apply_glass(&mut surfaces[index].1, key, value.clone(), *line)?;
    }
    for (_, glass) in &surfaces {
        glass.validate()?;
    }
    theme.surfaces = surfaces;

    // [tokens] goes through the one token reader, so the keys stay in one place
    let mut token_text = String::from("{\n");
    for (sec, key, value, line) in &lines {
        if sec == "tokens" {
            let v = number(value.clone(), *line)?;
            token_text.push_str(&format!("  \"{key}\": {v},\n"));
        }
    }
    token_text.push('}');
    theme.tokens = crate::tokens::Tokens::from_json(&token_text);

    // [layout]
    for (sec, key, value, line) in &lines {
        if sec != "layout" {
            continue;
        }
        match key.as_str() {
            "dock" => {
                let name = text_value(value.clone(), *line)?;
                theme.layout.dock = DockEdge::from_name(&name)
                    .ok_or_else(|| err(*line, "dock must be bottom, top, left or right"))?;
            }
            "widgets" => theme.layout.widgets = list(value.clone(), *line)?,
            "density" => {
                let name = text_value(value.clone(), *line)?;
                theme.layout.density = Density::from_name(&name)
                    .ok_or_else(|| err(*line, "density must be comfortable or compact"))?;
            }
            _ => {}
        }
    }

    Ok(theme)
}

/// The `key = value` lines of one glass block, without its `[glass]` header.
fn glass_body(g: &GlassParams) -> String {
    format!(
        "refraction_strength = {}\n\
edge_thickness = {}\n\
chromatic_aberration = {}\n\
frosted_opacity = {}\n\
grain_opacity = {}\n\
corner_radius = {}\n\
shadow_opacity = {}\n\
shadow_softness = {}\n\
opacity = {}\n\
blur_radius = {}\n\
tint = [{}, {}, {}]\n",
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
    )
}

/// Write a theme back out in the format `parse_theme` reads.
pub fn theme_to_toml(theme: &Theme) -> String {
    let mut out = format!(
        "schema = {}\nname = \"{}\"\n\n[glass]\n",
        theme.schema, theme.name
    );
    out.push_str(&glass_body(&theme.glass));

    out.push_str("\n[tokens]\n");
    for line in theme.tokens.to_json().lines() {
        let entry = line.trim().trim_end_matches(',');
        if let Some((key, value)) = entry.split_once(':') {
            out.push_str(&format!(
                "{} = {}\n",
                key.trim().trim_matches('"'),
                value.trim()
            ));
        }
    }

    for (role, glass) in &theme.surfaces {
        out.push_str(&format!("\n[glass.{role}]\n"));
        out.push_str(&glass_body(glass));
    }

    let widgets: Vec<String> = theme
        .layout
        .widgets
        .iter()
        .map(|s| format!("\"{s}\""))
        .collect();
    out.push_str(&format!(
        "\n[layout]\ndock = \"{}\"\nwidgets = [{}]\ndensity = \"{}\"\n",
        theme.layout.dock.as_str(),
        widgets.join(", "),
        theme.layout.density.as_str(),
    ));
    out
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

    #[test]
    fn a_theme_reads_its_sections() {
        let theme = parse_theme(
            r#"
            schema = 1
            name = "Midnight"

            [tokens]
            radius.card = 12
            motion.normal_ms = 250

            [glass]
            frosted_opacity = 0.62
            tint = [0.08, 0.09, 0.11]

            [layout]
            dock = "left"
            widgets = ["clock", "weather"]
            density = "compact"
            "#,
        )
        .expect("theme");
        assert_eq!(theme.schema, 1);
        assert_eq!(theme.name, "Midnight");
        assert_eq!(theme.glass.frosted_opacity, 0.62);
        assert_eq!(theme.glass.tint, [0.08, 0.09, 0.11]);
        assert_eq!(
            theme.glass.corner_radius,
            GlassParams::default().corner_radius
        );
        assert_eq!(theme.tokens.radius.card, 12.0);
        assert_eq!(theme.tokens.motion.normal_ms, 250);
        assert_eq!(theme.tokens.motion.fast_ms, 83); // untouched
        assert_eq!(theme.layout.dock, DockEdge::Left);
        assert_eq!(theme.layout.widgets, vec!["clock", "weather"]);
        assert_eq!(theme.layout.density, Density::Compact);
        assert_eq!(theme.layout.density.row_height(), 36.0);
    }

    #[test]
    fn a_role_starts_from_the_theme_glass_and_names_only_its_changes() {
        let theme = parse_theme(
            r#"
            [glass]
            frosted_opacity = 0.62
            corner_radius = 20

            [glass.panel]
            blur_radius = 22

            [glass.row]
            frosted_opacity = 0.10
            "#,
        )
        .expect("theme");
        let panel = theme.surface("panel");
        assert_eq!(panel.blur_radius, 22.0);
        assert_eq!(panel.frosted_opacity, 0.62); // inherited
        assert_eq!(panel.corner_radius, 20.0); // inherited
        let row = theme.surface("row");
        assert_eq!(row.frosted_opacity, 0.10);
        assert_eq!(row.corner_radius, 20.0);
        // a role the theme does not name draws with the base glass
        assert_eq!(theme.surface("tile"), &theme.glass);
    }

    #[test]
    fn an_unknown_role_is_ignored() {
        let theme =
            parse_theme("[glass.panel]\nblur_radius = 8\n[glass.widget]\nblur_radius = 2\n")
                .expect("theme");
        assert_eq!(theme.surfaces.len(), 1);
        assert_eq!(theme.surfaces[0].0, "panel");
    }

    #[test]
    fn a_role_value_out_of_range_is_refused() {
        let error = parse_theme("[glass.panel]\nblur_radius = 300\n").unwrap_err();
        assert!(error.message.contains("blur_radius"));
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let error = parse_theme("schema = 2\n").unwrap_err();
        assert!(error.message.contains("schema 2"));
        assert_eq!(error.line, 1);
    }

    #[test]
    fn a_bad_dock_edge_or_density_is_an_error() {
        assert!(parse_theme("[layout]\ndock = \"middle\"\n").is_err());
        assert!(parse_theme("[layout]\ndensity = \"roomy\"\n").is_err());
    }

    #[test]
    fn a_theme_round_trips_through_theme_to_toml() {
        let theme = parse_theme(
            r#"
            schema = 1
            name = "Midnight"

            [tokens]
            radius.card = 12
            motion.normal_ms = 250

            [glass]
            frosted_opacity = 0.62

            [glass.panel]
            blur_radius = 22

            [layout]
            dock = "left"
            widgets = ["clock"]
            density = "compact"
            "#,
        )
        .expect("theme");
        let text = theme_to_toml(&theme);
        let back = parse_theme(&text).expect("theme_to_toml output must parse");
        assert_eq!(back, theme);
    }

    #[test]
    fn the_six_roles_are_the_shells_surfaces() {
        assert_eq!(
            THEME_ROLES,
            ["panel", "row", "pill", "tile", "menubar", "flyout"]
        );
    }

    #[test]
    fn to_toml_writes_the_shell_section_back() {
        let mut c = Config::default();
        c.shell.dock_icon_scale = 0.5;
        c.shell.menu_icon_size = 30.0;
        c.shell.hide_taskbar = false;
        c.shell.soak_ms = 250;
        c.shell.theme = "midnight".to_string();
        let back = parse(&to_toml(&c)).expect("to_toml output must parse");
        assert_eq!(back.shell, c.shell);
    }

    #[test]
    fn a_glass_save_keeps_the_rest_of_the_file() {
        let text = "\
# my config
[glass]
corner_radius = 16.0   # the corners
opacity = 1.0
my_own_key = 7

[shell]
hide_taskbar = false

[future]
whatever = 1
";
        let glass = GlassParams {
            corner_radius: 28.0,
            ..Default::default()
        };
        let out = set_glass(text, &glass);
        // the comment, the unknown key, the other sections all survive
        assert!(out.contains("corner_radius = 28  # the corners"));
        assert!(out.contains("my_own_key = 7"));
        assert!(out.contains("[shell]\nhide_taskbar = false"));
        assert!(out.contains("[future]\nwhatever = 1"));
        // and the result still parses to the new glass with the old shell
        let back = parse(&out).expect("saved text must parse");
        assert_eq!(back.glass.corner_radius, 28.0);
        assert!(!back.shell.hide_taskbar);
        assert_eq!(back.glass.refraction_strength, glass.refraction_strength);
    }

    #[test]
    fn a_save_adds_the_missing_glass_keys_and_section() {
        let out = set_glass("[shell]\nhide_taskbar = false\n", &GlassParams::default());
        assert!(out.contains("[glass]"));
        assert!(out.contains("tint = [0.92, 0.96, 1]"));
        let back = parse(&out).expect("saved text must parse");
        assert_eq!(back.glass, GlassParams::default());
        assert!(!back.shell.hide_taskbar);
    }

    #[test]
    fn a_save_of_an_empty_file_is_a_glass_block() {
        let out = set_glass("", &GlassParams::default());
        assert!(out.starts_with("[glass]\n"));
        assert_eq!(parse(&out).expect("parse").glass, GlassParams::default());
    }
}
