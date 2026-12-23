use crate::{
    calc_result::CalcResult,
    expressions::{
        parser::{ArrayNode, Node},
        token::Error,
        types::CellReferenceIndex,
    },
    functions::math_and_trigonometry::array_size::check_array_size,
    model::Model,
};

fn calc_result_to_array_node(result: CalcResult) -> ArrayNode {
    match result {
        CalcResult::Number(n) => ArrayNode::Number(n),
        CalcResult::Boolean(b) => ArrayNode::Boolean(b),
        CalcResult::String(s) => ArrayNode::String(s),
        CalcResult::Error { error, .. } => ArrayNode::Error(error),
        CalcResult::EmptyCell | CalcResult::EmptyArg => ArrayNode::Empty,
        _ => ArrayNode::Error(Error::VALUE),
    }
}

/// The part of a range with the given (first, count) rows and columns, as a
/// reference. A blank in a range is not the same as one in an array: COUNTA
/// only counts the second one. `None` if `source` is not a range.
fn part_of_range(
    source: &CalcResult,
    rows: (usize, usize),
    columns: (usize, usize),
) -> Option<Node> {
    let CalcResult::Range { left, .. } = source else {
        return None;
    };
    let row1 = left.row + rows.0 as i32;
    let column1 = left.column + columns.0 as i32;
    Some(Node::RangeKind {
        sheet_name: None,
        sheet_index: left.sheet,
        absolute_row1: true,
        absolute_column1: true,
        row1,
        column1,
        absolute_row2: true,
        absolute_column2: true,
        row2: row1 + rows.1 as i32 - 1,
        column2: column1 + columns.1 as i32 - 1,
    })
}

impl<'a> Model<'a> {
    /// `=BYCOL(array, lambda)`
    ///
    /// Applies a LAMBDA to each column of `array`, returning a 1-row array of results.
    /// The lambda receives each column as an N×1 array, or a range if `array` is one.
    pub(crate) fn fn_bycol(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 2 {
            return CalcResult::new_args_number_error(cell);
        }

        let source = self.evaluate_node_with_reference(&args[0], cell);
        let data = match self.result_to_array(source.clone(), cell) {
            Ok(d) => d,
            Err(e) => return e,
        };

        if data.is_empty() || data[0].is_empty() {
            return CalcResult::new_error(Error::VALUE, cell, "empty array".to_string());
        }

        let lambda_result = self.evaluate_node_in_context(&args[1], cell);
        if lambda_result.is_error() {
            return lambda_result;
        }

        let num_cols = data[0].len();
        let mut results = Vec::with_capacity(num_cols);

        for j in 0..num_cols {
            let column = part_of_range(&source, (0, data.len()), (j, 1)).unwrap_or_else(|| {
                Node::ArrayKind(data.iter().map(|row| vec![row[j].clone()]).collect())
            });
            let result = self.call_lambda(lambda_result.clone(), &[column], cell);
            results.push(calc_result_to_array_node(result));
        }

        CalcResult::Array(vec![results])
    }

    /// `=BYROW(array, lambda)`
    ///
    /// Applies a LAMBDA to each row of `array`, returning a 1-column array of results.
    /// The lambda receives each row as a 1×M array, or a range if `array` is one.
    pub(crate) fn fn_byrow(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 2 {
            return CalcResult::new_args_number_error(cell);
        }

        let source = self.evaluate_node_with_reference(&args[0], cell);
        let data = match self.result_to_array(source.clone(), cell) {
            Ok(d) => d,
            Err(e) => return e,
        };

        if data.is_empty() || data[0].is_empty() {
            return CalcResult::new_error(Error::VALUE, cell, "empty array".to_string());
        }

        let lambda_result = self.evaluate_node_in_context(&args[1], cell);
        if lambda_result.is_error() {
            return lambda_result;
        }

        let mut results = Vec::with_capacity(data.len());

        for (i, row) in data.iter().enumerate() {
            let row = part_of_range(&source, (i, 1), (0, row.len()))
                .unwrap_or_else(|| Node::ArrayKind(vec![row.clone()]));
            let result = self.call_lambda(lambda_result.clone(), &[row], cell);
            results.push(vec![calc_result_to_array_node(result)]);
        }

        CalcResult::Array(results)
    }

    /// `=MAKEARRAY(rows, cols, lambda)`
    ///
    /// Returns an array of the given size by calling `lambda(row, col)` (1-based) for each cell.
    pub(crate) fn fn_makearray(&mut self, args: &[Node], cell: CellReferenceIndex) -> CalcResult {
        if args.len() != 3 {
            return CalcResult::new_args_number_error(cell);
        }

        let rows = match self.get_number(&args[0], cell) {
            Ok(f) => {
                let n = f.floor() as i64;
                if n < 1 {
                    return CalcResult::new_error(
                        Error::VALUE,
                        cell,
                        "rows must be >= 1".to_string(),
                    );
                }
                n as usize
            }
            Err(e) => return e,
        };

        let cols = match self.get_number(&args[1], cell) {
            Ok(f) => {
                let n = f.floor() as i64;
                if n < 1 {
                    return CalcResult::new_error(
                        Error::VALUE,
                        cell,
                        "cols must be >= 1".to_string(),
                    );
                }
                n as usize
            }
            Err(e) => return e,
        };

        if let Some((error, message)) = check_array_size(rows, cols) {
            return CalcResult::new_error(error, cell, message);
        }

        let lambda_result = self.evaluate_node_in_context(&args[2], cell);
        if lambda_result.is_error() {
            return lambda_result;
        }

        let mut result = Vec::with_capacity(rows);
        for r in 1..=rows {
            let mut row = Vec::with_capacity(cols);
            for c in 1..=cols {
                let cell_result = self.call_lambda_with_values(
                    lambda_result.clone(),
                    vec![CalcResult::Number(r as f64), CalcResult::Number(c as f64)],
                    cell,
                );
                row.push(calc_result_to_array_node(cell_result));
            }
            result.push(row);
        }

        CalcResult::Array(result)
    }
}
