//! Извлечение данных запроса с человеческим отказом.
//!
//! Штатные экстракторы axum при неверном теле или строке запроса отвечают своим
//! текстом — служебным и по-английски: «Failed to deserialize the JSON body
//! into the target type: missing field `title`». Этот текст видит пользователь.
//! У продуктов платформы русский интерфейс (и языковой гейт в конвейере), а
//! отказ — часть интерфейса, а не отладочный вывод.
//!
//! Обёртки ниже ведут себя как обычные `Json`, `Query` и `Path`, но отказ
//! приводят к общему виду ошибок приложения: понятная фраза по-русски и
//! исходная подробность отдельным полем — она нужна тому, кто пишет клиент.
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;

use crate::error::AppError;

/// Тело запроса в JSON.
#[derive(Debug, Clone, Copy, Default)]
pub struct Json<T>(pub T);

impl<S, T> FromRequest<S> for Json<T>
where
    axum::Json<T>: FromRequest<S, Rejection = JsonRejection>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match axum::Json::<T>::from_request(req, state).await {
            Ok(axum::Json(value)) => Ok(Json(value)),
            Err(rejection) => Err(AppError::BadRequestWithDetails(
                "Тело запроса не разобрано: проверьте состав и типы полей".into(),
                vec![rejection.body_text()],
            )),
        }
    }
}

/// Параметры строки запроса.
#[derive(Debug, Clone, Copy, Default)]
pub struct Query<T>(pub T);

impl<S, T> FromRequestParts<S> for Query<T>
where
    axum::extract::Query<T>: FromRequestParts<S, Rejection = QueryRejection>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match axum::extract::Query::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Query(value)) => Ok(Query(value)),
            Err(rejection) => Err(AppError::BadRequestWithDetails(
                "Параметры запроса не разобраны: проверьте их состав и значения".into(),
                vec![rejection.body_text()],
            )),
        }
    }
}

/// Части пути (идентификаторы в адресе).
#[derive(Debug, Clone, Copy, Default)]
pub struct Path<T>(pub T);

impl<S, T> FromRequestParts<S> for Path<T>
where
    axum::extract::Path<T>: FromRequestParts<S, Rejection = PathRejection>,
    S: Send + Sync,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        match axum::extract::Path::<T>::from_request_parts(parts, state).await {
            Ok(axum::extract::Path(value)) => Ok(Path(value)),
            // Чаще всего сюда попадают с непохожим на идентификатор адресом:
            // человек правил ссылку руками или перешёл по устаревшей.
            Err(rejection) => Err(AppError::BadRequestWithDetails(
                "Адрес запроса разобран неверно: проверьте идентификатор".into(),
                vec![rejection.body_text()],
            )),
        }
    }
}

/// Ответ в JSON.
///
/// Обёртка работает в обе стороны: обработчик и принимает ей тело, и отвечает
/// им же. Иначе пришлось бы держать в одном файле два разных `Json` — из ядра
/// для запроса и из axum для ответа, — и путать их при каждой правке.
impl<T: serde::Serialize> axum::response::IntoResponse for Json<T> {
    fn into_response(self) -> axum::response::Response {
        axum::Json(self.0).into_response()
    }
}
