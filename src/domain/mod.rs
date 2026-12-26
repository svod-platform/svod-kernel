//! Domain layer: models, lifecycle rules, access control, and storage port. Independent of the HTTP
//! framework and specific database.
pub mod access;
pub mod models;
pub mod repository;
pub mod schema;
pub mod settings;
