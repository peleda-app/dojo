/// First line of `docs/RULES.md` for the rules version this dojo ships.
pub const RULES_HEADER: &str = "<!-- dojo-rules v2 -->";

/// The files dojo ships to every repository; the binary embeds them, tests pass their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assets<'a> {
    /// `docs/RULES.md`, starting with a `<!-- dojo-rules vN -->` line.
    pub rules: &'a str,
    /// `scripts/check-unsafe.sh`.
    pub check_unsafe: &'a str,
    /// `fuzz/run.sh`.
    pub fuzz_run: &'a str,
    /// `scripts/check-fast.sh`.
    pub check_fast: &'a str,
    /// `CLA.md` of noncommercial repositories.
    pub cla: &'a str,
}

impl Assets<'_> {
    /// The first line of [`Assets::rules`], which names its version.
    pub fn rules_header(&self) -> &str {
        self.rules.lines().next().unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_is_the_first_line() {
        let a = Assets {
            rules: "<!-- dojo-rules v2 -->\n# Rules\n",
            check_unsafe: "",
            fuzz_run: "",
            check_fast: "",
            cla: "",
        };
        assert_eq!(a.rules_header(), RULES_HEADER);
        assert_eq!(Assets { rules: "", ..a }.rules_header(), "");
    }
}
