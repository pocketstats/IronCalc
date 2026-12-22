//! Repeated recalculation after changing a fixed set of input cells.
//!
//! A Monte Carlo run changes the same few cells thousands of times. Most of a
//! large workbook doesn't depend on them, so [`Model::recalc_plan`] works out
//! which formulas sit between the inputs and the outputs, and
//! [`Model::recalculate`] evaluates only those.
//!
//! Dependencies come from the parsed formulas, not from one evaluation, so both
//! branches of an `IF` count. When they can't be known in advance (`OFFSET`,
//! `INDIRECT`, computed ranges, named lambdas) there is no plan and the caller
//! must use [`Model::evaluate`].

use std::collections::{HashMap, HashSet};

use crate::{
    expressions::{parser::Node, types::CellReferenceIndex},
    functions::Function,
    model::{Model, ParsedDefinedName},
    types::{ArrayKind, Cell},
};

type Position = (u32, i32, i32);
/// (sheet, first row, first column, last row, last column)
type Area = (u32, i32, i32, i32, i32);

/// The formulas to evaluate when a set of inputs changes.
pub struct RecalcPlan {
    inputs: Vec<Position>,
    cells: Vec<Position>,
    /// Dynamic arrays among `cells`, with the extent they had when planned.
    spills: Vec<(Position, (i32, i32))>,
}

impl RecalcPlan {
    /// Number of formulas evaluated by each recalculation.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// True if no output depends on any input.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

fn contains(area: &Area, p: &Position) -> bool {
    area.0 == p.0 && area.1 <= p.1 && p.1 <= area.3 && area.2 <= p.2 && p.2 <= area.4
}

/// Where a formula is, the size it spills to and the areas it reads.
type FormulaCell = (Position, Option<(i32, i32)>, HashSet<Area>);

impl<'a> Model<'a> {
    /// Collects the areas `node` reads. Returns false if they can't be known.
    fn collect_areas(
        &self,
        node: &Node,
        at: Position,
        areas: &mut HashSet<Area>,
        random: &mut bool,
    ) -> bool {
        let row = |absolute: bool, r: i32| if absolute { r } else { r + at.1 };
        let column = |absolute: bool, c: i32| if absolute { c } else { c + at.2 };
        match node {
            Node::ReferenceKind {
                sheet_index,
                absolute_row,
                absolute_column,
                row: r,
                column: c,
                ..
            } => {
                let (r, c) = (row(*absolute_row, *r), column(*absolute_column, *c));
                areas.insert((*sheet_index, r, c, r, c));
                true
            }
            Node::RangeKind {
                sheet_index,
                absolute_row1,
                absolute_column1,
                row1,
                column1,
                absolute_row2,
                absolute_column2,
                row2,
                column2,
                ..
            } => {
                let (r1, r2) = (row(*absolute_row1, *row1), row(*absolute_row2, *row2));
                let (c1, c2) = (
                    column(*absolute_column1, *column1),
                    column(*absolute_column2, *column2),
                );
                areas.insert((*sheet_index, r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2)));
                true
            }
            Node::OpConcatenateKind { left, right }
            | Node::OpSumKind { left, right, .. }
            | Node::OpProductKind { left, right, .. }
            | Node::OpPowerKind { left, right }
            | Node::CompareKind { left, right, .. } => {
                self.collect_areas(left, at, areas, random)
                    && self.collect_areas(right, at, areas, random)
            }
            Node::UnaryKind { right: child, .. }
            | Node::ImplicitIntersection { child, .. }
            | Node::SpillRangeOperator { child }
            | Node::LambdaDefKind { body: child, .. } => {
                self.collect_areas(child, at, areas, random)
            }
            Node::LambdaCallKind { lambda, args } => {
                self.collect_areas(lambda, at, areas, random)
                    && args
                        .iter()
                        .all(|a| self.collect_areas(a, at, areas, random))
            }
            Node::FunctionKind { kind, args } => {
                match kind {
                    Function::Offset | Function::Indirect => return false,
                    Function::Rand | Function::Randbetween | Function::Randarray => *random = true,
                    _ => {}
                }
                args.iter()
                    .all(|a| self.collect_areas(a, at, areas, random))
            }
            Node::DefinedNameKind((name, scope, _)) => {
                match self
                    .parsed_defined_names
                    .get(&(*scope, name.to_lowercase()))
                {
                    Some(ParsedDefinedName::CellReference(c)) => {
                        areas.insert((c.sheet, c.row, c.column, c.row, c.column));
                        true
                    }
                    Some(ParsedDefinedName::RangeReference(r)) => {
                        areas.insert((
                            r.left.sheet,
                            r.left.row,
                            r.left.column,
                            r.right.row,
                            r.right.column,
                        ));
                        true
                    }
                    _ => false,
                }
            }
            Node::OpRangeKind { .. } | Node::NamedFunctionKind { .. } | Node::TableNameKind(_) => {
                false
            }
            Node::BooleanKind(_)
            | Node::NumberKind(_)
            | Node::StringKind(_)
            | Node::ArrayKind(_)
            | Node::NamedVariableKind { .. }
            | Node::ErrorKind(_)
            | Node::ParseErrorKind { .. }
            | Node::WrongReferenceKind { .. }
            | Node::WrongRangeKind { .. }
            | Node::EmptyArgKind => true,
        }
    }

    /// Plans the recalculation of `outputs` after `inputs` change. Call it on an
    /// evaluated model whose inputs already hold plain values. Returns `None` if
    /// some formula's dependencies can't be determined.
    pub fn recalc_plan(&self, inputs: &[Position], outputs: &[Position]) -> Option<RecalcPlan> {
        let mut formulas: Vec<FormulaCell> = Vec::new();
        let mut index: HashMap<Position, usize> = HashMap::new();
        let mut anchors: HashMap<Position, Position> = HashMap::new();
        let mut changed: Vec<Position> = inputs.to_vec();
        for (sheet, worksheet) in self.workbook.worksheets.iter().enumerate() {
            for (row, columns) in &worksheet.sheet_data {
                for (column, cell) in columns {
                    let at = (sheet as u32, *row, *column);
                    if let Cell::SpillCell { a, .. } = cell {
                        anchors.insert(at, (at.0, a.0, a.1));
                    }
                    let Some(f) = cell.get_formula() else {
                        continue;
                    };
                    let (node, _) = &self.parsed_formulas[sheet][f as usize];
                    let mut areas = HashSet::new();
                    let mut random = false;
                    if !self.collect_areas(node, at, &mut areas, &mut random) {
                        return None;
                    }
                    if random {
                        changed.push(at);
                    }
                    let spill = match cell {
                        Cell::ArrayFormula {
                            r,
                            kind: ArrayKind::Dynamic,
                            ..
                        } => Some(*r),
                        _ => None,
                    };
                    index.insert(at, formulas.len());
                    formulas.push((at, spill, areas));
                }
            }
        }
        let mut spilled: HashMap<Position, Vec<Position>> = HashMap::new();
        for (cell, anchor) in &anchors {
            spilled.entry(*anchor).or_default().push(*cell);
        }

        // Downstream: every formula an input can reach. Areas are shared by many
        // formulas, so test each distinct one once.
        let mut readers: HashMap<Area, Vec<usize>> = HashMap::new();
        for (i, (_, _, areas)) in formulas.iter().enumerate() {
            for area in areas {
                readers.entry(*area).or_default().push(i);
            }
        }
        let mut single: HashMap<Position, Vec<usize>> = HashMap::new();
        let mut wide: Vec<Vec<(Area, Vec<usize>)>> = (0..self.workbook.worksheets.len())
            .map(|_| Vec::new())
            .collect();
        for (area, list) in readers {
            if (area.1, area.2) == (area.3, area.4) {
                single.insert((area.0, area.1, area.2), list);
            } else if let Some(sheet) = wide.get_mut(area.0 as usize) {
                sheet.push((area, list));
            }
        }
        let mut affected: HashSet<Position> = HashSet::new();
        let mut seen: HashSet<Position> = changed.iter().copied().collect();
        affected.extend(changed.iter().filter(|p| index.contains_key(p)));
        while let Some(position) = changed.pop() {
            let mut reached: Vec<usize> = single.get(&position).cloned().unwrap_or_default();
            if let Some(areas) = wide.get_mut(position.0 as usize) {
                // Every reader of a matched area is now reached; drop the area.
                areas.retain(|(area, list)| {
                    let hit = contains(area, &position);
                    if hit {
                        reached.extend(list);
                    }
                    !hit
                });
            }
            let next = reached.into_iter().map(|i| formulas[i].0);
            for p in next.chain(spilled.get(&position).cloned().unwrap_or_default()) {
                if index.contains_key(&p) {
                    affected.insert(p);
                }
                if seen.insert(p) {
                    changed.push(p);
                }
            }
        }

        // Upstream: of those, only the ones the outputs read.
        let mut by_sheet: HashMap<u32, Vec<Position>> = HashMap::new();
        for p in affected
            .iter()
            .chain(anchors.keys().filter(|c| seen.contains(c)))
        {
            by_sheet.entry(p.0).or_default().push(*p);
        }
        let mut needed: HashSet<Position> = HashSet::new();
        let mut stack: Vec<Position> = outputs.to_vec();
        while let Some(p) = stack.pop() {
            let p = anchors.get(&p).copied().unwrap_or(p);
            if !affected.contains(&p) || !needed.insert(p) {
                continue;
            }
            for area in &formulas[index[&p]].2 {
                if let Some(candidates) = by_sheet.get(&area.0) {
                    stack.extend(candidates.iter().filter(|c| contains(area, c)));
                }
            }
        }
        // Inputs hold values now; a formula there would be overwritten anyway.
        for input in inputs {
            needed.remove(input);
        }
        let mut cells: Vec<Position> = needed.into_iter().collect();
        cells.sort_unstable();
        let spills = cells
            .iter()
            .filter_map(|p| formulas[index[p]].1.map(|r| (*p, r)))
            .collect();
        Some(RecalcPlan {
            inputs: inputs.to_vec(),
            cells,
            spills,
        })
    }

    /// Re-evaluates the planned formulas after the inputs changed. Everything
    /// else keeps its value from the last [`Model::evaluate`]. Returns false if a
    /// dynamic array changed size, in which case the caller must run a full
    /// [`Model::evaluate`].
    pub fn recalculate(&mut self, plan: &RecalcPlan) -> bool {
        for position in &plan.cells {
            self.cells.remove(position);
        }
        self.match_index.retain(|(sheet, column, first, last), _| {
            !plan
                .inputs
                .iter()
                .any(|p| p.0 == *sheet && p.2 == *column && (*first..=*last).contains(&p.1))
        });
        self.support.clear();
        self.variable_stack.clear();
        self.lambdas.clear();
        let reference = |p: &Position| CellReferenceIndex {
            sheet: p.0,
            row: p.1,
            column: p.2,
        };
        // Arrays first, as in `evaluate`, so cells reading a spill see new values.
        for (position, _) in &plan.spills {
            self.evaluate_cell(reference(position));
        }
        for position in &plan.cells {
            self.evaluate_cell(reference(position));
        }
        plan.spills.iter().all(|(p, extent)| {
            let cell = self
                .workbook
                .worksheet(p.0)
                .ok()
                .and_then(|w| w.cell(p.1, p.2));
            matches!(cell, Some(Cell::ArrayFormula { r, .. }) if r == extent)
        })
    }
}
