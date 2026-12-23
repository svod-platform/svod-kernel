//! Состав серверной сборки.
//!
//! Приложение задаёт набор плагинов, схему объекта и модель ролей. Хост использует
//! их при запуске приложения.
use crate::authz::RoleModel;
use crate::domain::schema::ObjectSchema;
use crate::plugin::Plugin;
use crate::storage::StorageMode;

pub trait Product: Send + Sync {
    /// Стабильный идентификатор (значение переменной `PRODUCT`).
    fn id(&self) -> &'static str;

    /// Человекочитаемое имя — для логов и интерфейса.
    fn name(&self) -> &'static str;

    /// Схема полей объекта: типы, поля, группы, обязательность, переводимость.
    fn schema(&self) -> ObjectSchema;

    /// Роли и возможности, доступные в приложении.
    fn role_model(&self) -> RoleModel;

    /// Как сборка подключает и готовит хранилища.
    fn storage_mode(&self) -> StorageMode;

    /// Состав плагинов: и общие блоки платформы, и свой домен.
    fn plugins(&self) -> Vec<Box<dyn Plugin>>;

    /// Обернуть `/api/v1` слоями продукта (фильтры запросов поверх маршрутов
    /// плагинов). Пути внутри — без префикса `/api/v1`. По умолчанию слоёв нет.
    ///
    /// Здесь задаются общие правила для маршрутов нескольких плагинов,
    /// например проверка области действия токена.
    fn layer(&self, api: axum::Router, _state: &crate::AppState) -> axum::Router {
        api
    }
}

/// Каталог продуктов сборки: из чего хост может выбирать.
pub struct Products(Vec<Box<dyn Product>>);

impl Products {
    pub fn new(products: Vec<Box<dyn Product>>) -> Self {
        Products(products)
    }

    /// Продукт по идентификатору.
    pub fn find(&self, id: &str) -> Option<&dyn Product> {
        self.0.iter().find(|p| p.id() == id).map(|p| p.as_ref())
    }

    /// Идентификаторы всех продуктов сборки (для сообщения об ошибке).
    pub fn ids(&self) -> Vec<&'static str> {
        self.0.iter().map(|p| p.id()).collect()
    }
}

/// Сведения о продукте, которые видит интерфейс.
///
/// Версия здесь — версия ХОСТА продукта (его `CARGO_PKG_VERSION`), а не
/// платформенного плагина. Это не мелочь: `/config` показывает её
/// пользователю, а выкат беты штампует версию из тега именно в манифест
/// хоста. Пока эндпоинт отдавал `env!("CARGO_PKG_VERSION")` своего крейта, в
/// интерфейс уходила версия плагина — образ помечен одним, приложение
/// рапортует другое.
#[derive(Debug, Clone)]
pub struct ProductInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
}

crate::port!(ProductInfo, "ProductInfo");
