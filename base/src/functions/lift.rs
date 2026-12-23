//! Arrays in arguments that take a single value.
//!
//! `LARGE(A1:A9,{1,2,3})` calls LARGE three times and gives an array with the
//! three results. Functions listed in [`takes_single_value`] get this without
//! having to know about it: [`Model::lift_single_values`] calls them once per
//! element, with the array replaced by the element.

use crate::{
    arithmetic::bcast_idx,
    calc_result::CalcResult,
    cast::calc_result_to_array_node,
    expressions::{
        parser::{
            static_analysis::{run_static_analysis_on_node, StaticResult},
            ArrayNode, Node,
        },
        token::Error,
        types::CellReferenceIndex,
    },
    functions::Function,
    model::Model,
};

/// True if the argument at `index` is a single value and the function relies on
/// [`Model::lift_single_values`] to be given an array there. Functions that deal
/// with arrays themselves (`ABS`, `LEFT`, `SUMIFS`...) are not listed.
///
/// In Excel some of these (EDATE, EOMONTH, YEARFRAC, WORKDAY...) take arrays but
/// give `#VALUE!` for a range, unless it is written `+A1:A9`. The parser drops
/// that plus sign, so here they take both.
pub(crate) fn takes_single_value(kind: &Function, index: usize) -> bool {
    match kind {
        Function::Round
        | Function::Roundup
        | Function::Rounddown
        | Function::Mround
        | Function::Trunc
        | Function::Ceiling
        | Function::CeilingMath
        | Function::CeilingPrecise
        | Function::IsoCeiling
        | Function::EcmaCeiling
        | Function::Floor
        | Function::FloorMath
        | Function::FloorPrecise
        | Function::Mod
        | Function::Quotient
        | Function::Log
        | Function::Atan2
        | Function::Combin
        | Function::Combina
        | Function::Permut
        | Function::Permutationa
        | Function::Base
        | Function::Decimal
        | Function::Roman
        | Function::Bitand
        | Function::Bitor
        | Function::Bitxor
        | Function::Bitlshift
        | Function::Bitrshift
        | Function::Delta
        | Function::Gestep
        | Function::Convert
        | Function::Not
        | Function::Ifs
        | Function::Switch
        | Function::N
        | Function::Value
        | Function::Numbervalue
        | Function::Fixed
        | Function::Dollar
        | Function::Char
        | Function::Code
        | Function::Textafter
        | Function::Textbefore
        | Function::Regextest
        | Function::Regexreplace
        | Function::Edate
        | Function::Eomonth
        | Function::Days
        | Function::Days360
        | Function::Yearfrac
        | Function::Datevalue
        | Function::Timevalue
        | Function::Time
        | Function::Hour
        | Function::Minute
        | Function::Second
        | Function::Weeknum
        | Function::Isoweeknum
        | Function::Datedif
        | Function::Pmt
        | Function::Pv
        | Function::Fv
        | Function::Nper
        | Function::Rate
        | Function::Ipmt
        | Function::Ppmt
        | Function::Ispmt
        | Function::Cumipmt
        | Function::Cumprinc
        | Function::Sln
        | Function::Syd
        | Function::Db
        | Function::Ddb
        | Function::Effect
        | Function::Nominal
        | Function::Rri
        | Function::Pduration
        | Function::Dollarde
        | Function::Dollarfr
        | Function::BetaDist
        | Function::BetaInv
        | Function::BinomDist
        | Function::BinomInv
        | Function::ChisqDist
        | Function::ChisqDistRT
        | Function::ChisqInv
        | Function::ChisqInvRT
        | Function::ConfidenceNorm
        | Function::ConfidenceT
        | Function::ExponDist
        | Function::FDist
        | Function::FDistRT
        | Function::FInv
        | Function::FInvRT
        | Function::Fisher
        | Function::FisherInv
        | Function::Gamma
        | Function::GammaDist
        | Function::GammaInv
        | Function::GammaLn
        | Function::GammaLnPrecise
        | Function::Gauss
        | Function::HypGeomDist
        | Function::LogNormDist
        | Function::LogNormInv
        | Function::NegbinomDist
        | Function::NormDist
        | Function::NormInv
        | Function::NormSdist
        | Function::NormSInv
        | Function::Phi
        | Function::PoissonDist
        | Function::Standardize
        | Function::TDist
        | Function::TDist2T
        | Function::TDistRT
        | Function::TInv
        | Function::TInv2T
        | Function::WeibullDist
        | Function::BetaDistCompat
        | Function::BetaInvCompat
        | Function::BinomDistCompat
        | Function::ChiDistCompat
        | Function::ChiInvCompat
        | Function::ConfidenceCompat
        | Function::CritbinomCompat
        | Function::ExponDistCompat
        | Function::FDistCompat
        | Function::FInvCompat
        | Function::GammaDistCompat
        | Function::GammaInvCompat
        | Function::LogNormDistCompat
        | Function::LoginvCompat
        | Function::NormDistCompat
        | Function::NormInvCompat
        | Function::NormSDistCompat
        | Function::NormSInvCompat
        | Function::PoissonCompat
        | Function::TDistCompat
        | Function::TInvCompat
        | Function::WeibullCompat => true,
        Function::Large
        | Function::Small
        | Function::PercentileInc
        | Function::PercentileExc
        | Function::PercentileCompat
        | Function::PercentrankInc
        | Function::PercentrankExc
        | Function::PercentrankCompat
        | Function::QuartileInc
        | Function::QuartileExc
        | Function::QuartileCompat => index == 1,
        Function::RankEq
        | Function::RankAvg
        | Function::RankCompat
        | Function::Match
        | Function::Xmatch
        | Function::Lookup
        | Function::Xlookup
        | Function::Npv => index == 0,
        Function::Vlookup | Function::Hlookup => index == 0 || index == 2,
        Function::Index => index > 0,
        Function::Networkdays
        | Function::NetworkdaysIntl
        | Function::Workday
        | Function::WorkdayIntl => index < 2,
        _ => false,
    }
}

/// True if an array at `index` decides whether the call is lifted at all. IFS
/// and SWITCH only read the values they need, so arrays among those don't count.
pub(crate) fn decides_lifting(kind: &Function, index: usize, arg_count: usize) -> bool {
    match kind {
        Function::Ifs => index.is_multiple_of(2),
        Function::Switch => index == 0 || (index % 2 == 1 && index + 1 < arg_count),
        _ => takes_single_value(kind, index),
    }
}

fn mentions_variable(node: &Node) -> bool {
    match node {
        Node::NamedVariableKind { .. } => true,
        Node::UnaryKind { right, .. } => mentions_variable(right),
        Node::OpConcatenateKind { left, right }
        | Node::OpSumKind { left, right, .. }
        | Node::OpProductKind { left, right, .. }
        | Node::OpPowerKind { left, right, .. }
        | Node::CompareKind { left, right, .. } => {
            mentions_variable(left) || mentions_variable(right)
        }
        Node::FunctionKind { args, .. } => args.iter().any(mentions_variable),
        _ => false,
    }
}

/// True if `node` can't evaluate to an array or a range. The static analysis
/// takes the variables of LET and LAMBDA for single values, but they can hold
/// arrays.
fn is_single_value(node: &Node) -> bool {
    match node {
        Node::NumberKind(_)
        | Node::StringKind(_)
        | Node::BooleanKind(_)
        | Node::ErrorKind(_)
        | Node::EmptyArgKind
        | Node::ReferenceKind { .. } => true,
        _ => {
            !mentions_variable(node)
                && matches!(run_static_analysis_on_node(node), StaticResult::Scalar)
        }
    }
}

/// A node that evaluates to `value`; `empty` stands for an empty cell.
pub(crate) fn array_node_to_node(value: &ArrayNode, empty: &Node) -> Node {
    match value {
        ArrayNode::Number(n) => Node::NumberKind(*n),
        ArrayNode::Boolean(b) => Node::BooleanKind(*b),
        // Quotes are doubled in string nodes, as they are in formulas.
        ArrayNode::String(s) => Node::StringKind(s.replace('"', "\"\"")),
        ArrayNode::Error(e) => Node::ErrorKind(e.clone()),
        ArrayNode::Empty => empty.clone(),
    }
}

impl<'a> Model<'a> {
    /// Evaluates a call with arrays where single values go. Returns `None` if
    /// there are none, and the function can be called as it is.
    pub(crate) fn lift_single_values(
        &mut self,
        kind: &Function,
        args: &[Node],
        cell: CellReferenceIndex,
    ) -> Option<CalcResult> {
        let count = args.len();
        if (0..count).all(|i| !decides_lifting(kind, i, count) || is_single_value(&args[i])) {
            return None;
        }
        // A blank is looked up as a zero. Elsewhere it is like an empty argument.
        let empty = match kind {
            Function::Match
            | Function::Xmatch
            | Function::Lookup
            | Function::Xlookup
            | Function::Vlookup
            | Function::Hlookup => Node::NumberKind(0.0),
            _ => Node::EmptyArgKind,
        };
        let mut arrays = Vec::new();
        let mut call = args.to_vec();
        for deciding in [true, false] {
            for index in 0..count {
                if decides_lifting(kind, index, count) != deciding
                    || !takes_single_value(kind, index)
                    || is_single_value(&args[index])
                {
                    continue;
                }
                let value = self.evaluate_node_in_context(&args[index], cell);
                let array = match value {
                    CalcResult::Array(array) => array,
                    CalcResult::Range { left, mut right }
                        if left.sheet == right.sheet
                            && (left.row != right.row || left.column != right.column) =>
                    {
                        if matches!(kind, Function::N) {
                            // Only the first cell counts.
                            return Some(match self.evaluate_cell(left) {
                                CalcResult::String(_) => CalcResult::Number(0.0),
                                CalcResult::Boolean(b) => CalcResult::Number(f64::from(b)),
                                CalcResult::EmptyCell => CalcResult::Number(0.0),
                                value => value,
                            });
                        }
                        match self.clip_to_used_area(
                            left.sheet,
                            left.row,
                            left.column,
                            right.row,
                            right.column,
                        ) {
                            Ok((row, column)) => {
                                right.row = row;
                                right.column = column;
                            }
                            Err(message) => {
                                return Some(CalcResult::new_error(Error::ERROR, cell, message))
                            }
                        }
                        self.evaluate_range(left, right)
                    }
                    value @ (CalcResult::Number(_)
                    | CalcResult::Boolean(_)
                    | CalcResult::String(_)) => {
                        vec![vec![calc_result_to_array_node(value)]]
                    }
                    // Left to the function. It knows if it needs the value, and
                    // an error keeps the cell it comes from.
                    _ => continue,
                };
                if array.len() == 1 && array[0].len() == 1 {
                    // Already evaluated: don't do it again.
                    call[index] = array_node_to_node(&array[0][0], &empty);
                } else {
                    arrays.push((index, array));
                }
            }
            if deciding && arrays.is_empty() {
                return Some(self.call_function(kind, &call, cell));
            }
        }
        Some(self.call_per_element(call, &arrays, &empty, |model, call| {
            model.call_function(kind, call, cell)
        }))
    }

    /// Calls `function` once per element of `arrays`, which are broadcast against
    /// each other, with the elements in place of the arguments they come from.
    pub(crate) fn call_per_element(
        &mut self,
        mut call: Vec<Node>,
        arrays: &[(usize, Vec<Vec<ArrayNode>>)],
        empty: &Node,
        function: impl Fn(&mut Self, &[Node]) -> CalcResult,
    ) -> CalcResult {
        let rows = arrays.iter().map(|(_, a)| a.len()).max().unwrap_or(0);
        let columns = arrays
            .iter()
            .map(|(_, a)| a.first().map_or(0, |r| r.len()))
            .max()
            .unwrap_or(0);
        let mut output = Vec::with_capacity(rows);
        for i in 0..rows {
            let mut out_row = Vec::with_capacity(columns);
            for j in 0..columns {
                let mut hole = false;
                for (index, array) in arrays {
                    match array_element(array, i, j) {
                        Some(e) => call[*index] = array_node_to_node(e, empty),
                        None => hole = true,
                    }
                }
                out_row.push(if hole {
                    ArrayNode::Error(Error::NA)
                } else {
                    match function(self, &call) {
                        // An element can't be an array. Excel keeps its first value.
                        CalcResult::Array(array) => array
                            .into_iter()
                            .flatten()
                            .next()
                            .unwrap_or(ArrayNode::Error(Error::VALUE)),
                        CalcResult::Range { left, .. } => {
                            calc_result_to_array_node(self.evaluate_cell(left))
                        }
                        value => calc_result_to_array_node(value),
                    }
                });
            }
            output.push(out_row);
        }
        CalcResult::Array(output)
    }
}

/// The element of `array` at a position of the array it is broadcast to.
pub(crate) fn array_element(
    array: &[Vec<ArrayNode>],
    row: usize,
    column: usize,
) -> Option<&ArrayNode> {
    let row = array.get(bcast_idx(array.len(), row)?)?;
    row.get(bcast_idx(row.len(), column)?)
}
