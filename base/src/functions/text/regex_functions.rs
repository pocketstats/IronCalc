#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use regex::{self as regex_error, Regex, RegexBuilder};
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
use regex_lite::{self as regex_error, Regex, RegexBuilder};

use crate::{
    calc_result::CalcResult,
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    model::Model,
};

fn compile(pattern: &str, ignore_case: bool) -> Result<Regex, regex_error::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(ignore_case)
        .build()
}

impl<'a> Model<'a> {
    /// The case_sensitivity argument: 0 or missing for case sensitive, 1 to
    /// ignore the case.
    fn ignore_case(
        &mut self,
        arg: Option<&Node>,
        cell: CellReferenceIndex,
    ) -> Result<bool, CalcResult> {
        let Some(arg) = arg else {
            return Ok(false);
        };
        match self.get_number(arg, cell)?.trunc() as i32 {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(CalcResult::new_error(
                Error::VALUE,
                cell,
                "case_sensitivity must be 0 or 1".to_string(),
            )),
        }
    }

    /// REGEXEXTRACT(text, regular_expression, [return_all], [case_sensitivity])
    ///
    /// Returns the first substring of `text` that matches `regular_expression`.
    /// If the pattern contains capture groups, returns the content of the first group.
    /// When the optional `return_all` argument is 1, returns a horizontal array of
    /// every match (one match per column) instead of only the first one.
    /// Returns #N/A if there is no match, #VALUE! if the regex is invalid.
    pub(crate) fn fn_regexextract(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> CalcResult {
        if args.len() < 2 || args.len() > 4 {
            return CalcResult::new_args_number_error(cell);
        }
        let text = match self.get_string(&args[0], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let pattern = match self.get_string(&args[1], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let return_all = if args.len() > 2 {
            match self.get_number(&args[2], cell) {
                Ok(n) => n != 0.0,
                Err(e) => return e,
            }
        } else {
            false
        };
        let ignore_case = match self.ignore_case(args.get(3), cell) {
            Ok(b) => b,
            Err(e) => return e,
        };
        let re = match compile(&pattern, ignore_case) {
            Ok(r) => r,
            Err(_) => {
                return CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    "Invalid regular expression".to_string(),
                )
            }
        };
        if return_all {
            let row: Vec<ArrayNode> = re
                .find_iter(&text)
                .map(|m| ArrayNode::String(m.as_str().to_string()))
                .collect();
            if row.is_empty() {
                return CalcResult::new_error(Error::NA, cell, "No match found".to_string());
            }
            CalcResult::Array(vec![row])
        } else {
            match re.captures(&text) {
                None => CalcResult::new_error(Error::NA, cell, "No match found".to_string()),
                Some(caps) => {
                    // If there is at least one explicit capture group, return group 1.
                    // Otherwise return the full match (group 0).
                    let matched = if caps.len() > 1 {
                        caps.get(1).map_or("", |m| m.as_str())
                    } else {
                        caps.get(0).map_or("", |m| m.as_str())
                    };
                    CalcResult::String(matched.to_string())
                }
            }
        }
    }

    /// REGEXREPLACE(text, regular_expression, replacement, [occurrence], [case_sensitivity])
    ///
    /// Replaces every substring of `text` that matches `regular_expression` with
    /// `replacement`. Returns #VALUE! if the regex is invalid.
    pub(crate) fn fn_regexreplace(
        &mut self,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> CalcResult {
        if !(3..=5).contains(&args.len()) {
            return CalcResult::new_args_number_error(cell);
        }
        let text = match self.get_string(&args[0], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let pattern = match self.get_string(&args[1], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let replacement = match self.get_string(&args[2], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let occurrence = match args.get(3).map(|arg| self.get_number(arg, cell)) {
            Some(Ok(n)) => n.trunc() as i32,
            Some(Err(e)) => return e,
            None => 0,
        };
        let ignore_case = match self.ignore_case(args.get(4), cell) {
            Ok(b) => b,
            Err(e) => return e,
        };
        let re = match compile(&pattern, ignore_case) {
            Ok(r) => r,
            Err(_) => {
                return CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    "Invalid regular expression".to_string(),
                )
            }
        };
        if occurrence == 0 {
            return CalcResult::String(re.replace_all(&text, replacement.as_str()).into_owned());
        }
        // A negative occurrence counts from the end.
        let matches: Vec<_> = re.captures_iter(&text).collect();
        let index = if occurrence > 0 {
            occurrence as usize - 1
        } else {
            matches
                .len()
                .wrapping_sub(occurrence.unsigned_abs() as usize)
        };
        let Some((captures, whole)) = matches.get(index).and_then(|c| Some((c, c.get(0)?))) else {
            return CalcResult::String(text);
        };
        let mut result = text[..whole.start()].to_string();
        captures.expand(&replacement, &mut result);
        result.push_str(&text[whole.end()..]);
        CalcResult::String(result)
    }

    /// REGEXTEST(text, regular_expression, [case_sensitivity])
    ///
    /// Returns `TRUE` if `regular_expression` matches anywhere in `text`, `FALSE`
    /// otherwise. Returns #VALUE! if the regex is invalid.
    pub(crate) fn fn_regextest(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if !(2..=3).contains(&args.len()) {
            return CalcResult::new_args_number_error(cell);
        }
        let text = match self.get_string(&args[0], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let pattern = match self.get_string(&args[1], cell) {
            Ok(s) => s,
            Err(e) => return e,
        };
        let ignore_case = match self.ignore_case(args.get(2), cell) {
            Ok(b) => b,
            Err(e) => return e,
        };
        let re = match compile(&pattern, ignore_case) {
            Ok(r) => r,
            Err(_) => {
                return CalcResult::new_error(
                    Error::VALUE,
                    cell,
                    "Invalid regular expression".to_string(),
                )
            }
        };
        CalcResult::Boolean(re.is_match(&text))
    }
}
