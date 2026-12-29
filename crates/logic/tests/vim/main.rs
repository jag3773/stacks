//! Vim mode, key by key, through a small editor that applies the operations.

#![allow(clippy::disallowed_methods)] // the comparison with the real Vim writes its script in a folder of its own

mod against_vim;
mod displayed;
mod editor;
mod mappings;
mod modes;
mod motions;
mod objects;
mod operators;
mod registers;
mod robust;
mod search;
mod visual;

/// The rows the real Vim must agree with: all but the few where this mode differs on purpose.
const TABLES: &[&[editor::Row]] = &[
    modes::ROWS,
    motions::ROWS,
    motions::ACROSS_LINES,
    operators::ROWS,
    operators::SINGLE_KEYS,
    operators::EDGES,
    objects::ROWS,
    objects::PARAGRAPHS,
    registers::PUT,
    registers::REPEAT,
    search::ROWS,
    visual::ROWS,
    visual::OBJECTS,
];
