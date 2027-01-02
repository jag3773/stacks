#![allow(clippy::disallowed_methods)]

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
