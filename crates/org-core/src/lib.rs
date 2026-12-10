pub mod capture;
pub mod context;
pub mod cookies;
pub mod date;
pub mod document;
pub mod drawer;
pub mod link;
pub mod list;
pub mod list_ops;
pub mod ops;
pub mod outline;
pub mod planning;
pub mod repeat;
pub mod priority;
pub mod scan;
pub mod settings;
pub mod table;
pub mod table_ops;
pub mod timestamp;
pub mod width;
pub use capture::*;
pub use context::*;
pub use cookies::*;
pub use date::*;
pub use document::*;
pub use drawer::*;
pub use link::*;
pub use list::*;
pub use list_ops::*;
pub use ops::*;
pub use outline::*;
pub use planning::*;
pub use repeat::*;
pub use priority::*;
pub use scan::*;
pub use settings::*;
pub use table::*;
pub use table_ops::*;
pub use timestamp::*;
pub use width::*;

#[cfg(test)]
mod tests {
    #[test]
    fn smoke() {
        assert_eq!(2 + 2, 4);
    }
}
