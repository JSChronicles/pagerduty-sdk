use crate::{Client, Error, Rest, RestRequest, models};
#[cfg(feature = "incidents")]
use crate::{Incident, IncidentStatus};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::marker::PhantomData;

/// REST operations with generated request and response types.
pub struct TypedRest<'a>(Rest<'a>);

impl Client {
    /// Access schema-derived REST request builders.
    pub fn typed(&self) -> TypedRest<'_> {
        TypedRest(self.rest())
    }

    #[cfg(feature = "incidents")]
    /// Incident inventory with typed filtering.
    pub fn incidents(&self) -> Incidents<'_> {
        Incidents(self)
    }
}

/// One typed REST operation. R is the response, B the JSON body and I a collection item.
#[must_use = "call send or all to execute"]
pub struct TypedRequest<R, B, I> {
    request: RestRequest,
    collection: &'static str,
    types: PhantomData<(R, B, I)>,
}

impl<R: DeserializeOwned, B: Serialize, I: DeserializeOwned> TypedRequest<R, B, I> {
    /// Add query parameters, including repeated names.
    pub fn query<T: Serialize + ?Sized>(mut self, params: &T) -> Self {
        self.request = self.request.query(params);
        self
    }

    /// Set the acting user's email.
    pub fn from_email(mut self, email: &str) -> Self {
        self.request = self.request.from_email(email);
        self
    }

    /// Set the operation's JSON body.
    pub fn body(mut self, body: &B) -> Self {
        self.request = self.request.json(body);
        self
    }

    /// Execute one request and decode its response.
    pub async fn send(self) -> Result<R, Error> {
        serde_json::from_value(self.request.send().await?)
            .map_err(|_| Error::InvalidResponse("unexpected REST response shape"))
    }

    /// Collect a GET response's single array, following offset or cursor pages.
    /// Use [RestRequest::all] for ambiguous collection names.
    pub async fn all(self) -> Result<Vec<I>, Error> {
        self.request.all(self.collection).await
    }
}

macro_rules! typed_operations {
    ($($gate:literal $name:ident($($arg:ident),*) $response:ty, $body:ty, $item:ty, $key:literal;)*) => {
        impl TypedRest<'_> {
            $(
                #[cfg(feature=$gate)]
                #[doc = concat!("Typed equivalent of [Rest::", stringify!($name), "].")]
                pub fn $name(&self, $($arg: &str),*) -> TypedRequest<$response,$body,$item> {
                    TypedRequest {
                        request: self.0.$name($($arg),*),
                        collection: $key,
                        types: PhantomData,
                    }
                }
            )*
        }
    }
}
include!("typed_operations.rs");

#[cfg(feature = "incidents")]
/// Incident operations.
pub struct Incidents<'a>(&'a Client);

#[cfg(feature = "incidents")]
impl Incidents<'_> {
    /// Start a paginated incident search.
    pub fn list(&self) -> IncidentList {
        IncidentList(self.0.rest().list_incidents())
    }
}

#[cfg(feature = "incidents")]
/// A paginated incident search.
#[must_use]
pub struct IncidentList(RestRequest);

#[cfg(feature = "incidents")]
impl IncidentList {
    /// Include this incident status. May be repeated.
    pub fn status(mut self, status: IncidentStatus) -> Self {
        self.0 = self.0.query(&[("statuses[]", status)]);
        self
    }

    /// Restrict the search to a service. May be repeated.
    pub fn service(mut self, id: &str) -> Self {
        self.0 = self.0.query(&[("service_ids[]", id)]);
        self
    }

    /// Retrieve all matching incidents.
    pub async fn send(self) -> Result<Vec<Incident>, Error> {
        self.0.all("incidents").await
    }
}
