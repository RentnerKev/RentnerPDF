//! The React path's markup (D-09): the dialect `@rentnerkev/pdf/react`
//! renders with `react-dom/static`, decoded into the same IR as JSON input.

mod common;

#[path = "markup/equality.rs"]
mod equality;
#[path = "markup/incomplete.rs"]
mod incomplete;
#[path = "markup/lexical.rs"]
mod lexical;
#[path = "markup/limits.rs"]
mod limits;
#[path = "markup/properties.rs"]
mod properties;
#[path = "markup/support.rs"]
mod support;
#[path = "markup/tree.rs"]
mod tree;
