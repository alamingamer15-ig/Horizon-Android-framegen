//! Frame generation experiments.
//!
//! The FSR 3.1 implementation is retained for the full-quality path. The small
//! block-matching implementation is an intentionally simpler GLES-friendly prototype.

#[allow(dead_code)]
mod interpolation;
#[allow(dead_code)]
mod optical_flow;
#[allow(dead_code)]
mod simple;

pub(super) use simple::SimpleFrameGen;
