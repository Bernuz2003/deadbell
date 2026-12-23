//! Deadbell checks that security sensors ring when they should.
//!
//! The host side (`lab`, `disk`, `vm`) boots an offline VM; the guest side (`guest`) performs real
//! actions next to a running sensor; `verdict` judges what rang, `compare` two runs, `report` prints.

pub mod compare;
pub mod disk;
pub mod guest;
pub mod lab;
pub mod observation;
pub mod report;
pub mod scenario;
pub mod sensor;
pub mod verdict;
pub mod vm;
