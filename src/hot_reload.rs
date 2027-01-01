//! Shader hot reload — `PROBLEMS.md` §13.
//!
//! The state machine only: a changed `.wgsl` file is validated (in the real
//! app: `naga`), and only a shader that passes replaces the last good one.
//! A file that fails to compile keeps the previous shader running.

/// Why a change was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReloadError(pub String);

/// The last good shader and its version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reloader {
    source: String,
    version: u32,
}

impl Reloader {
    pub fn new(source: &str) -> Self {
        Self {
            source: source.to_string(),
            version: 1,
        }
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn version(&self) -> u32 {
        self.version
    }

    /// A file change was seen. `validate` is the shader compiler: `Ok(())`
    /// swaps the source in and bumps the version; `Err` keeps the last good
    /// source. Re-reading the same text does nothing and does not bump.
    pub fn on_change<F>(&mut self, candidate: &str, validate: F) -> Result<u32, ReloadError>
    where
        F: Fn(&str) -> Result<(), String>,
    {
        if candidate == self.source {
            return Ok(self.version);
        }
        match validate(candidate) {
            Ok(()) => {
                self.source = candidate.to_string();
                self.version += 1;
                Ok(self.version)
            }
            Err(message) => Err(ReloadError(message)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(_: &str) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn a_valid_change_is_swapped_in_and_bumps_the_version() {
        let mut r = Reloader::new("old");
        assert_eq!(r.version(), 1);
        assert_eq!(r.on_change("new", ok), Ok(2));
        assert_eq!(r.source(), "new");
        assert_eq!(r.version(), 2);
    }

    #[test]
    fn a_change_that_does_not_compile_keeps_the_last_good_shader() {
        let mut r = Reloader::new("good");
        let result = r.on_change("broken", |_| Err("unknown identifier".to_string()));
        assert_eq!(result, Err(ReloadError("unknown identifier".to_string())));
        assert_eq!(r.source(), "good");
        assert_eq!(r.version(), 1);
    }

    #[test]
    fn the_same_text_again_is_not_a_change() {
        let mut r = Reloader::new("same");
        assert_eq!(
            r.on_change("same", |_| Err("must not be called".to_string())),
            Ok(1)
        );
        assert_eq!(r.version(), 1);
    }

    #[test]
    fn a_failed_change_then_a_good_one_recovers() {
        let mut r = Reloader::new("v1");
        assert!(r.on_change("bad", |_| Err("nope".into())).is_err());
        assert_eq!(r.source(), "v1");
        assert_eq!(r.on_change("v2", ok), Ok(2));
        assert_eq!(r.source(), "v2");
    }

    #[test]
    fn the_validator_sees_the_candidate_text() {
        let mut r = Reloader::new("a");
        let seen = std::cell::RefCell::new(String::new());
        let _ = r.on_change("b", |text| {
            *seen.borrow_mut() = text.to_string();
            Ok(())
        });
        assert_eq!(*seen.borrow(), "b");
    }
}
