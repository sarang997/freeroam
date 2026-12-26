//! Road signs and shop boards.
//!
//! [`signs_mesh`] gives the metal of all signs of a patch, and [`paint`] what is written on one of them. [`Boards`] keeps
//! the painted ones on the pages of an atlas and has new ones painted by workers.
pub mod atlas;
pub mod canvas;
pub mod hindi;
pub mod painter;
pub mod shapes;

pub use atlas::{key_of, Atlas, Boards, Fresh, Slot, MARGIN, MIPS, PAGE};
pub use hindi::hindi;
pub use painter::{is_cut, paint, size_of, tone_of};
pub use shapes::{outline_of, signs_mesh, Facet, BANDED, FACET, SIGN_SHIFT};
