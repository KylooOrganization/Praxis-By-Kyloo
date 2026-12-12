//! Tiempo real dentro del proceso.
//!
//! Hay un solo proceso, así que un canal `broadcast` basta: cada conexión SSE se suscribe y se
//! queda con los eventos cuyo público la incluye. El evento no lleva contenido sensible, solo qué
//! cambió y dónde; el cliente vuelve a pedir el dato por la API normal, que sí aplica permisos.

use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize)]
pub struct Event {
    pub kind: String,
    pub data: Value,
    #[serde(skip)]
    pub audience: Vec<Uuid>,
}

#[derive(Clone)]
pub struct Events {
    tx: broadcast::Sender<Event>,
}

impl Events {
    pub fn new() -> Self {
        let (tx, _) = broadcast::channel(1024);
        Self { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }

    pub fn emit(&self, kind: &str, data: Value, audience: Vec<Uuid>) {
        // Sin suscriptores `send` devuelve error: no es un fallo.
        let _ = self.tx.send(Event {
            kind: kind.to_string(),
            data,
            audience,
        });
    }
}
