//! Contracts about AI: `ai/v1` to ask a model, `ask/v1` to let the user ask about some text,
//! `translator/v1` to translate and rewrite,
//! `translator.engines/v1` to add an engine that translates.

pub mod ai;
pub mod ask;
pub mod codes;
pub mod direction;
pub mod engines;
pub mod fake;
pub mod translation;
pub mod translator;
pub mod usage;
