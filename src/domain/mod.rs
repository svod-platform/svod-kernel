//! Доменный слой: модели, правила жизненного цикла, доступ, порт хранилища.
//! Не зависит от HTTP-фреймворка и конкретной СУБД.
pub mod access;
pub mod lifecycle;
pub mod models;
pub mod reference;
pub mod repository;
pub mod schema;
pub mod settings;
