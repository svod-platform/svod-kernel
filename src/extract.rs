//! Extract request data with a human-readable rejection.
//!
//! Axum includes deserialization details in rejection messages. Keep those details separate from
//! the summary shown to users.
//!
//! These extractors preserve `Json`, `Query`, and `Path` behavior and return the shared application
//! error format.
use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;

use crate::error::AppError;

/// JSON request body.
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
                "Could not parse request body: check field names and types".into(),
                vec![rejection.body_text()],
            )),
        }
    }
}

/// Query string parameters.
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
                "Could not parse query parameters: check their names and values".into(),
                vec![rejection.body_text()],
            )),
        }
    }
}

/// Path segments (IDs in the URL).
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
            // Most often, this happens when someone opens a URL that doesn't look like an ID: they
            // edited the link by hand or followed an outdated one.
            Err(rejection) => Err(AppError::BadRequestWithDetails(
                "Could not parse request address: check the identifier".into(),
                vec![rejection.body_text()],
            )),
        }
    }
}

/// JSON response.
///
/// The wrapper works both ways: the handler accepts its body and responds with the same type.
/// Otherwise, we'd need two different `Json` types in one file—the core one for the request and
/// axum's for the response—and have to keep them straight with every change.
impl<T: serde::Serialize> axum::response::IntoResponse for Json<T> {
    fn into_response(self) -> axum::response::Response {
        axum::Json(self.0).into_response()
    }
}
